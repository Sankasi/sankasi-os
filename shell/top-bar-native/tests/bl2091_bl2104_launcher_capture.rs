//! BL2091 and BL2104 (session tests): the populated launcher grid and the search panel, captured from the real bar process.
//! (harness from BL1954)
//! was: the launcher and the overview do not stack. The real bar opens its launcher; the compositor's overview opening closes it in
//! the same frame (the main loop's dismissal, run here exactly as main.rs runs it); opening the launcher from the overview closes the
//! overview. Only the surviving surface has the keyboard.
use sankasi_compositor::{
    backend::Presented,
    inspect::A11y,
    state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

fn app_names() -> Vec<&'static str> {
    // the long names of the review capture, and two groups for the search tests: two "Quartz" (query quartz: 2 results), four "Keyring" (query key: those four, Keyboard and Accessibility: 6)
    vec!["Firefox", "ImageMagick", "NVIDIA X Server Settings", "Quartz Alpha", "Quartz Beta", "Keyring One", "Keyring Two", "Keyring Three", "Keyring Four"]
}

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
/// The tests of this binary set process-wide variables (HOME, XDG_RUNTIME_DIR, ...) and each binds its own socket under
/// them, so two at once see each other's directory ("belongs to a running compositor"): the environment is held by one
/// test at a time, for as long as its `Environment` lives (the lock is taken before the old values are read).
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}
struct Environment(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>, Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, old) in &self.1 {
            match old {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
    }
}

struct Live {
    _child: Process,
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    _env: Environment,
}

impl Live {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(env_lock(), ["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "XDG_DATA_HOME", "XDG_DATA_DIRS", "SANKASI_NO_XWAYLAND"].into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        // only the fixture apps: no system desktop files
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
        std::env::set_var("XDG_DATA_DIRS", root.path().join("nodata"));
        let apps = root.path().join("data/applications");
        std::fs::create_dir_all(&apps).unwrap();
        for name in app_names() {
            let id: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            std::fs::write(apps.join(format!("{id}.desktop")), format!("[Desktop Entry]\nType=Application\nName={name}\nExec=true\nCategories=Utility;\n")).unwrap();
        }
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(root.path().join(".config/sankasi/desktop.json"), r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true}}"#).unwrap();
        let output = OutputConfig { name: "BL2091".into(), physical_size: (1280, 720), scale: 1.0, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        Self { _child: Process(child), socket, state, root, _env: env }
    }

    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
        // main.rs: "the overview opened: the launcher and the other bar popovers close"
        if std::mem::take(&mut self.state.pending_dismiss_bar_popovers) {
            self.socket.dismiss_bar_popovers(&self.state);
        }
        std::thread::sleep(Duration::from_millis(3));
    }

    #[track_caller]
    fn wait(&mut self, mut ready: impl FnMut(&mut Self) -> bool) {
        let start = Instant::now();
        loop {
            self.pump();
            if ready(self) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "not observed at {}: {}", std::panic::Location::caller(), std::fs::read_to_string(self.root.path().join("bar.log")).unwrap_or_default());
        }
    }

    fn bar(&self) -> Option<ShellSurfaceId> {
        self.state.shell_surfaces.values().find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()).map(|s| s.id)
    }

    fn launcher_mapped(&self) -> bool {
        self.state.shell_surfaces.values().any(|s| s.namespace == "sankasi-launcher" && s.client_pixels.is_some() && s.visible)
    }

    fn click_apps(&mut self) {
        let mut x = None;
        self.wait(|l| {
            let Some(bar) = l.bar() else { return false };
            let trees = l.socket.inspect_surfaces();
            let Some(A11y::Tree(tree)) = trees.bands.get(&bar) else { return false };
            x = tree["children"].as_array().unwrap().iter().find(|n| n["name"].as_str().is_some_and(|s| s.starts_with("Apps"))).map(|n| n["x"].as_f64().unwrap() + n["w"].as_f64().unwrap() / 2.0);
            x.is_some()
        });
        let bar = self.bar().unwrap();
        let x = x.unwrap();
        self.socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, None);
        for down in [true, false] {
            self.socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, Some((0x110, down)));
        }
    }
}


fn press(live: &mut Live, code: u32) {
    live.socket.send_keyboard_key(code, true, None, &mut live.state);
    live.socket.send_keyboard_key(code, false, None, &mut live.state);
}
fn settle(live: &mut Live, ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        live.pump();
    }
}
struct Shot {
    w: usize,
    h: usize,
    px: Vec<u8>,
}
impl Shot {
    /// (r, g, b) at (x, y)
    fn at(&self, x: usize, y: usize) -> [i32; 3] {
        let i = (y * self.w + x) * 4;
        [self.px[i + 2] as i32, self.px[i + 1] as i32, self.px[i] as i32]
    }
    fn bright(&self, x: usize, y: usize) -> bool {
        let c = self.at(x, y);
        (c[0] + c[1] + c[2]) / 3 > 150
    }
    fn differs(&self, x: usize, y: usize, bg: [i32; 3]) -> bool {
        let c = self.at(x, y);
        (0..3).any(|k| (c[k] - bg[k]).abs() > 12)
    }
}
fn launcher(live: &Live) -> (ShellSurfaceId, Shot) {
    let s = live.state.shell_surfaces.values().find(|s| s.namespace == "sankasi-launcher" && s.client_pixels.is_some()).unwrap();
    let p = s.client_pixels.as_ref().unwrap();
    (s.id, Shot { w: p.width as usize, h: p.height as usize, px: p.pixels.clone() })
}
/// The bar's a11y nodes (key, name, x, y, w, h, focused) that belong to the popup.
fn popup_nodes(live: &mut Live) -> Vec<(String, String, f64, f64, f64, f64, bool)> {
    let Some(bar) = live.bar() else { return vec![] };
    let trees = live.socket.inspect_surfaces();
    let Some(A11y::Tree(tree)) = trees.bands.get(&bar) else { return vec![] };
    tree["children"].as_array().unwrap().iter().filter(|n| n["key"].as_str().is_some_and(|k| k.starts_with("popup-") || k == "launcher-tooltip"))
        .map(|n| (n["key"].as_str().unwrap().to_string(), n["name"].as_str().unwrap_or("").to_string(), n["x"].as_f64().unwrap(), n["y"].as_f64().unwrap(), n["w"].as_f64().unwrap(), n["h"].as_f64().unwrap(), n["focused"].as_bool().unwrap_or(false)))
        .collect()
}
fn open_launcher(live: &mut Live) {
    live.wait(|l| l.bar().is_some());
    for _ in 0..40 {
        live.pump();
    }
    live.click_apps();
    live.wait(|l| l.launcher_mapped());
    settle(live, 400);
}

/// Rows of ink (bright pixels) in the x range of the tile's label band, as (first, last) y, or None.
fn ink_rows(s: &Shot, x0: usize, x1: usize, y0: usize, y1: usize) -> Option<(usize, usize)> {
    let rows: Vec<usize> = (y0..y1.min(s.h)).filter(|&y| (x0..x1.min(s.w)).any(|x| s.bright(x, y))).collect();
    rows.first().copied().zip(rows.last().copied())
}

#[test]
fn bl2091_the_captured_grid_has_one_13px_line_per_label_with_an_ellipsis_and_the_full_name_on_hover_and_focus() {
    let mut live = Live::new();
    open_launcher(&mut live);
    let (id, shot) = launcher(&live);
    let nodes = popup_nodes(&mut live);
    let tile = |name: &str| nodes.iter().find(|n| n.0.starts_with("popup-") && n.1 == name).unwrap_or_else(|| panic!("{name} in {:?}", nodes.iter().map(|n| &n.1).collect::<Vec<_>>())).clone();
    let (mut caps, mut cuts) = (vec![], vec![]);
    for name in ["Firefox", "ImageMagick", "NVIDIA X Server Settings"] {
        let t = tile(name);
        let (tx, ty, tw, th) = (t.2 as usize, t.3 as usize, t.4 as usize, t.5 as usize);
        let label_y = ty + 9 + 32 + 8; // ICON_TOP + ICON_PX + ICON_GAP
        // the label is one line: all its ink is inside the one 18 px line, and the room below it (a second line) is empty
        let (first, last) = ink_rows(&shot, tx, tx + tw, label_y, label_y + 18).unwrap_or_else(|| panic!("{name}: no label ink"));
        assert!(ink_rows(&shot, tx + 2, tx + tw - 2, label_y + 18, ty + th - 4).is_none(), "{name}: nothing on a second line");
        // the capital letter (F, I, N) is the same height in every label: the same 13 px size, none shrunk
        let x_first = (tx..tx + tw).find(|&x| (label_y..label_y + 18).any(|y| shot.bright(x, y))).unwrap();
        let cap = ink_rows(&shot, x_first, x_first + 2, label_y, label_y + 18).unwrap();
        caps.push((name, cap.1 - cap.0 + 1));
        // cut: the label's right end is the ellipsis (three dots on the baseline) and the text fills the label width
        let x_last = (tx..tx + tw).rev().find(|&x| (label_y..label_y + 18).any(|y| shot.bright(x, y))).unwrap();
        let end = ink_rows(&shot, x_last.saturating_sub(5), x_last + 1, label_y, label_y + 18).unwrap();
        let ellipsis = end.1 == cap.1 && end.1 - end.0 <= 3 && x_last + 2 >= tx + tw - 8;
        cuts.push((name, ellipsis));
        let _ = (first, last);
    }
    assert!(cuts.contains(&("NVIDIA X Server Settings", true)), "the long name ends in an ellipsis: {cuts:?}");
    assert!(cuts.contains(&("Firefox", false)), "a short name has none: {cuts:?}");
    let is_cut = |name: &str| cuts.iter().any(|c| c.0 == name && c.1);
    assert!(caps.iter().all(|c| c.1 == caps[0].1), "equal label text height: {caps:?}");

    // hover: the full name appears as a tooltip
    assert!(!popup_nodes(&mut live).iter().any(|n| n.0 == "launcher-tooltip"), "no tooltip at rest");
    let t = tile("NVIDIA X Server Settings");
    let (hx, hy) = (t.2 + t.4 / 2.0, t.3 + 20.0);
    let before = shot.px.clone();
    live.socket.send_pointer_to_layer(id, (0, 0), hx - 3.0, hy, None);
    live.socket.send_pointer_to_layer(id, (0, 0), hx, hy, None);
    settle(&mut live, 300);
    let (_, probe) = launcher(&live);
    let _ = probe;
    live.wait(|l| popup_nodes(l).iter().any(|n| n.0 == "launcher-tooltip"));
    settle(&mut live, 300);
    let tip = popup_nodes(&mut live).into_iter().find(|n| n.0 == "launcher-tooltip").unwrap();
    assert_eq!(tip.1, "NVIDIA X Server Settings", "the tooltip carries the full name");
    let (_, hovered) = launcher(&live);
    assert!(hovered.px != before, "the popup's pixels changed");
    let (ty, th, tx, tw) = (t.3 as usize, t.5 as usize, t.2 as usize, t.4 as usize);
    // under the label, inside the tile's own bottom padding, the tooltip's text now spans wider than the tile
    let band = ink_rows(&hovered, 0, hovered.w, ty + 9 + 32 + 8 + 18 + 4, ty + th).is_some();
    assert!(band, "tooltip ink under the label");
    let ink_x: Vec<usize> = (0..hovered.w).filter(|&x| (ty + 9 + 32 + 8 + 18 + 4..ty + th).any(|y| hovered.bright(x, y))).collect();
    assert!(ink_x.last().unwrap() - ink_x.first().unwrap() > tw, "the full name is wider than the tile: {} px vs {tw} (tile at {tx})", ink_x.last().unwrap() - ink_x.first().unwrap());

    // an uncut name has no tooltip
    let f = tile("Firefox");
    assert!(!is_cut("Firefox"));
    live.socket.send_pointer_to_layer(id, (0, 0), f.2 + f.4 / 2.0, f.3 + 20.0, None);
    live.wait(|l| !popup_nodes(l).iter().any(|n| n.0 == "launcher-tooltip"));

    // keyboard focus: moving the selection to the cut name shows its full name too (the tree follows each key within a moment)
    live.socket.send_pointer_to_layer(id, (0, 0), 5.0, 5.0, None);
    live.socket.send_pointer_to_layer(id, (0, 0), 7.0, 6.0, None);
    settle(&mut live, 500);
    let focused = |l: &mut Live| popup_nodes(l).into_iter().find(|n| n.0.starts_with("popup-") && n.6).map(|n| n.1);
    let mut found = false;
    for _ in 0..12 {
        let prev = focused(&mut live);
        press(&mut live, 106); // Right
        live.wait(|l| focused(l) != prev);
        let n = popup_nodes(&mut live);
        let on = n.iter().find(|x| x.0.starts_with("popup-") && x.6).map(|x| x.1.clone());
        let tip = n.iter().find(|x| x.0 == "launcher-tooltip").map(|x| x.1.clone());
        if on.as_deref() == Some("NVIDIA X Server Settings") {
            assert_eq!(tip.as_deref(), Some("NVIDIA X Server Settings"));
            found = true;
            break;
        }
        match on.as_deref() {
            Some(name) if is_cut(name) => assert_eq!(tip.as_deref(), Some(name), "a cut name has its tooltip"),
            Some(name) if cuts.iter().any(|c| c.0 == name) => assert_eq!(tip, None, "{name}: no tooltip for a whole name"),
            _ => {}
        }
    }
    assert!(found, "keyboard focus reached the cut name");
}

#[test]
fn bl2104_the_search_panel_has_no_empty_area_below_the_last_row_and_the_field_does_not_move() {
    let mut live = Live::new();
    open_launcher(&mut live);
    let mut shots = vec![];
    for (query, count_want) in [(&[16u32, 22, 30, 19, 20, 44][..], 2usize), (&[37u32, 18, 21][..], 6usize)] {
        // "quartz" -> 2 results; then "key" -> 6 results
        if shots.len() == 1 {
            for _ in 0..6 {
                press(&mut live, 14); // Backspace
            }
        }
        for &k in query {
            press(&mut live, k);
        }
        settle(&mut live, 700);
        let nodes = popup_nodes(&mut live);
        let rows = nodes.iter().filter(|n| n.0.starts_with("popup-")).count();
        assert_eq!(rows, count_want, "results for the query: {:?}", nodes.iter().map(|n| &n.1).collect::<Vec<_>>());
        let (_, shot) = launcher(&live);
        shots.push((shot, nodes));
    }
    let bg_of = |s: &Shot| s.at(10, s.h / 2);
    let mut heights = vec![];
    for (s, nodes) in &shots {
        let bg = bg_of(s);
        // the lowest row with anything on it (inside the side padding, above the rounded bottom corners)
        let lowest = (0..s.h - 2).rev().find(|&y| (24..s.w - 24).any(|x| s.differs(x, y, bg))).unwrap();
        heights.push(s.h);
        // the last row (its a11y rectangle) ends one padding step (16 px) above the panel bottom, the lowest ink is inside that row,
        // and nothing is drawn between the row and the bottom padding
        let last = nodes.iter().filter(|n| n.0.starts_with("popup-")).max_by(|a, b| (a.3 + a.5).total_cmp(&(b.3 + b.5))).unwrap();
        let (row_top, row_end) = (last.3, last.3 + last.5);
        assert!((s.h as f64 - row_end - 16.0).abs() <= 1.0, "the last row ends within one padding step of the panel bottom: row ends {row_end}, panel {}", s.h);
        assert!(lowest as f64 <= row_end + 1.0 && lowest as f64 >= row_top, "the lowest ink ({lowest}) is inside the last row {row_top}..{row_end}: no empty area, nothing under it");
    }
    assert!(heights[1] > heights[0], "six results are taller than two: {heights:?}");
    // the field: the edges of the pill along a vertical line near its right end, and its left and right ends, are identical
    let edges = |s: &Shot| -> Vec<(usize, [i32; 3])> { (0..64).map(|y| (y, s.at(s.w - 40, y))).collect() };
    assert_eq!(edges(&shots[0].0), edges(&shots[1].0), "the field's right end is identical at 2 and 6 results");
    let ends = |s: &Shot| -> Vec<[i32; 3]> { (0..12).chain(s.w - 12..s.w).map(|x| s.at(x, 24)).collect() };
    assert_eq!(ends(&shots[0].0), ends(&shots[1].0), "the field's ends are identical");
    assert_eq!(shots[0].0.w, shots[1].0.w);
}

