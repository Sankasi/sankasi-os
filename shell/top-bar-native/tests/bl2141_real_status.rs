//! BL2141: the real bar's status area against python-dbusmock services. A private system bus carries dbusmock's UPower and
//! NetworkManager (the bar reads them through the `upower` and `nmcli` clients, as on a real machine): adding a battery to UPower
//! brings the Battery item and its popover, removing it takes them away; plugging an Ethernet connection into NetworkManager and
//! unplugging it changes the network item and its text; and through all of it the clock does not move. dbusmock lives in a
//! virtualenv under /data on the build hosts (`SANKASI_TEST_DBUSMOCK_VENV` names another): see tools/dbusmock-venv.md.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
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
            match old {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
    }
}
struct Live {
    child: Process,
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    bar: ShellSurfaceId,
    _env: Environment,
}
impl Live {
    fn new(system_bus: &str, sys_net: &std::path::Path) -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND"].into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(root.path().join(".config/sankasi/desktop.json"), r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true},"pinned_apps":[]}"#).unwrap();
        let output = OutputConfig { name: "BL2141".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("HOME", root.path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("DBUS_SYSTEM_BUS_ADDRESS", system_bus)
            .env("SANKASI_SYS_NET", sys_net)
            .env("PATH", "/usr/bin:/bin")
            .env("RUST_LOG", "info")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        let mut live = Self { child: Process(child), socket, state, root, bar: ShellSurfaceId(0), _env: env };
        let mut bar = None;
        live.wait(|l| {
            bar = l.state.shell_surfaces.values().find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()).map(|s| s.id);
            bar.is_some() && l.target("user").is_some()
        });
        live.bar = bar.unwrap();
        // the bar settles its layout in the first seconds (a status item arrives, the buttons shift): let it, so a click lands where
        // the layout file says
        let mut last = (live.target("volume"), Instant::now());
        live.wait(|l| {
            let now = l.target("volume");
            if now != last.0 {
                last = (now, Instant::now());
            }
            last.1.elapsed() > Duration::from_millis(1500)
        });
        live
    }
    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
        assert!(self.child.0.try_wait().unwrap().is_none(), "bar exited: {}", self.log());
        std::thread::sleep(Duration::from_millis(3));
    }
    fn log(&self) -> String {
        std::fs::read_to_string(self.root.path().join("bar.log")).unwrap_or_default()
    }
    #[track_caller]
    fn wait(&mut self, mut done: impl FnMut(&mut Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            self.pump();
            if done(self) {
                return;
            }
            assert!(Instant::now() < end, "not observed at {}: {}", std::panic::Location::caller(), self.log());
        }
    }
    fn settle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.pump();
        }
    }
    /// Centre x of the bar button of this kind, from the layout the bar publishes.
    fn target(&self, kind: &str) -> Option<f64> {
        let layout: serde_json::Value = serde_json::from_slice(&std::fs::read(self.root.path().join("run/sankasi/top-bar-layout.json")).ok()?).ok()?;
        let e = layout.as_array()?.iter().find(|e| e["kind"] == kind)?;
        Some(e["x"].as_f64()? + e["w"].as_f64()? / 2.0)
    }
    fn has(&self, ns: &str) -> bool {
        self.state.shell_surfaces.values().any(|s| s.namespace == ns)
    }
    /// The name of the bar button under bar-x  in the published tree (what it is, whatever the layout does next).
    fn name_at(&mut self, x: f64) -> Option<String> {
        let surfaces = self.socket.inspect_surfaces();
        let Some(A11y::Tree(tree)) = surfaces.bands.get(&self.bar) else { return None };
        tree["children"].as_array().unwrap().iter().find(|n| n["y"].as_f64().unwrap_or(99.0) < 28.0 && n["x"].as_f64().unwrap() <= x && x < n["x"].as_f64().unwrap() + n["w"].as_f64().unwrap()).map(|n| n["name"].as_str().unwrap_or("").to_string())
    }
    /// The names of the bar's buttons that the accessibility tree marks focused.
    fn focused_names(&mut self) -> Vec<String> {
        let surfaces = self.socket.inspect_surfaces();
        let Some(A11y::Tree(tree)) = surfaces.bands.get(&self.bar) else { return vec![] };
        tree["children"].as_array().unwrap().iter().filter(|n| n["focused"] == true && n["y"].as_f64().unwrap_or(0.0) < 28.0).map(|n| n["name"].as_str().unwrap_or("").to_string()).collect()
    }
    /// The bar's buttons that the accessibility tree marks focused: their centre x.
    fn focused(&mut self) -> Vec<f64> {
        let surfaces = self.socket.inspect_surfaces();
        let Some(A11y::Tree(tree)) = surfaces.bands.get(&self.bar) else { return vec![] };
        tree["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["focused"] == true && n["y"].as_f64().unwrap_or(0.0) < 28.0)
            .map(|n| n["x"].as_f64().unwrap() + n["w"].as_f64().unwrap() / 2.0)
            .collect()
    }
    /// Wait until exactly the button named  is the focused one (found by name: the bar may reflow while a popover is open).
    #[track_caller]
    fn wait_focused(&mut self, name: &str) {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            self.pump();
            let f = self.focused_names();
            if f == [name.to_string()] {
                return;
            }
            let dump: Vec<String> = {
                let surfaces = self.socket.inspect_surfaces();
                match surfaces.bands.get(&self.bar) {
                    Some(A11y::Tree(t)) => t["children"].as_array().unwrap().iter().map(|n| format!("{}@{}{}", n["name"].as_str().unwrap_or(""), n["x"], if n["focused"] == true { "*" } else { "" })).collect(),
                    _ => vec![],
                }
            };
            assert!(Instant::now() < end, "focused {f:?}, wanted {name:?}; tree: {dump:?}; log: {:?}", self.log().lines().filter(|l| l.contains("BL1880") || l.contains("popup")).collect::<Vec<_>>());
        }
    }
    fn click_bar(&mut self, x: f64) {
        let bar = self.bar;
        for button in [None, Some((0x110, true)), Some((0x110, false))] {
            self.socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, button);
        }
    }
    fn key(&mut self, code: u32) {
        self.socket.send_keyboard_key(code, true, None, &mut self.state);
        self.socket.send_keyboard_key(code, false, None, &mut self.state);
    }
    fn open(&mut self, kind: &str, ns: &str) -> String {
        // the bar can reflow just as the click lands (a status item arriving): the button is looked up again and clicked again
        for attempt in 0..6 {
            let x = self.target(kind).unwrap_or_else(|| panic!("no {kind} in the layout"));
            let name = self.name_at(x).unwrap_or_default();
            self.click_bar(x);
            let end = Instant::now() + Duration::from_secs(3);
            while Instant::now() < end {
                self.pump();
                if self.state.shell_surfaces.values().any(|s| s.namespace == ns && s.client_pixels.is_some()) {
                    self.settle(60);
                    return name;
                }
            }
            // a click that toggled something else open: close it before trying again
            self.socket.unfocus_top_bar(&mut self.state);
            self.settle(100);
            assert!(attempt < 5, "{kind}: the popover {ns} never opened: {}", self.log());
        }
        unreachable!()
    }
}


const DEFAULT_VENV: &str = "/data/sk-dbusmock-venv";

fn venv() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("SANKASI_TEST_DBUSMOCK_VENV").unwrap_or_else(|_| DEFAULT_VENV.into()))
}

/// A private system bus with dbusmock UPower and NetworkManager on it.
struct MockBus {
    dir: std::path::PathBuf,
    children: Vec<Child>,
}

impl MockBus {
    fn start() -> Self {
        let python = venv().join("bin/python");
        assert!(python.exists(), "the dbusmock venv is missing at {}", venv().display());
        let dir = std::env::temp_dir().join(format!("bl2141-{}-{:x}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut me = MockBus { dir, children: Vec::new() };
        let bus = Command::new("dbus-daemon").args(["--session", "--nofork", &format!("--address=unix:path={}", me.dir.join("bus").display())]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("dbus-daemon");
        me.children.push(bus);
        let t = Instant::now();
        while !me.dir.join("bus").exists() {
            assert!(t.elapsed() < Duration::from_secs(10), "the private bus did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
        for (template, name) in [("upower", "org.freedesktop.UPower"), ("networkmanager", "org.freedesktop.NetworkManager")] {
            let log = std::fs::File::create(me.dir.join(format!("{template}.log"))).unwrap();
            let child = Command::new(&python)
                .args(["-m", "dbusmock", "--system", "--template", template])
                .env("DBUS_SYSTEM_BUS_ADDRESS", me.address())
                .env("DBUS_SESSION_BUS_ADDRESS", me.address())
                .stdin(Stdio::null())
                .stdout(Stdio::from(log.try_clone().unwrap()))
                .stderr(Stdio::from(log))
                .spawn()
                .expect("dbusmock");
            me.children.push(child);
            let t = Instant::now();
            loop {
                let o = Command::new("busctl").args(["--address", &me.address(), "status", name]).output().unwrap();
                if o.status.success() {
                    break;
                }
                assert!(t.elapsed() < Duration::from_secs(20), "{name} never appeared on the private bus");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        me
    }
    fn address(&self) -> String {
        format!("unix:path={}", self.dir.join("bus").display())
    }
    /// Run python against the mock bus (`bus` is the system bus); returns stdout.
    fn python(&self, code: &str) -> String {
        let o = Command::new(venv().join("bin/python"))
            .args(["-c", &format!("import dbus\nbus = dbus.SystemBus()\n{code}")])
            .env("DBUS_SYSTEM_BUS_ADDRESS", self.address())
            .output()
            .expect("python");
        assert!(o.status.success(), "python failed: {}\n{code}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }
}

impl Drop for MockBus {
    fn drop(&mut self) {
        for c in self.children.iter_mut().rev() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Live {
    /// The bar's buttons in its published tree: (name, x).
    fn buttons(&mut self) -> Vec<(String, f64)> {
        let surfaces = self.socket.inspect_surfaces();
        let Some(A11y::Tree(t)) = surfaces.bands.get(&self.bar) else { return vec![] };
        t["children"].as_array().unwrap().iter().filter(|n| n["y"].as_f64().unwrap_or(99.0) < 28.0).map(|n| (n["name"].as_str().unwrap_or("").to_string(), n["x"].as_f64().unwrap_or(-1.0))).collect()
    }
    fn button(&mut self, prefix: &str) -> Option<(String, f64)> {
        self.buttons().into_iter().find(|(n, _)| n.starts_with(prefix))
    }
    /// The clock's x as the bar lays it out.
    fn clock_x(&self) -> f64 {
        let layout: serde_json::Value = serde_json::from_slice(&std::fs::read(self.root.path().join("run/sankasi/top-bar-layout.json")).unwrap()).unwrap();
        let e = layout.as_array().unwrap().iter().find(|e| e["kind"] == "datetime").expect("a clock in the layout");
        e["x"].as_f64().unwrap()
    }
    /// Every name in the bar's published tree (the open popover's rows follow the bar's buttons).
    fn rows(&mut self) -> Vec<String> {
        let surfaces = self.socket.inspect_surfaces();
        let Some(A11y::Tree(t)) = surfaces.bands.get(&self.bar) else { return vec![] };
        t["children"].as_array().unwrap().iter().filter_map(|n| n["name"].as_str().map(str::to_string)).collect()
    }
    /// Wait (the bar reads the host every 5 s) until `done`.
    #[track_caller]
    fn wait_status(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(25);
        loop {
            self.pump();
            if done(self) {
                return;
            }
            assert!(Instant::now() < end, "not seen within 25 s: {what}; bar buttons {:?}", self.buttons());
        }
    }
}

#[test]
fn bl2141_a_battery_and_an_ethernet_cable_come_and_go_on_the_real_bar_and_the_clock_stays_put() {
    // The bar reads UPower and NetworkManager through the `upower` and `nmcli` clients, run with PATH=/usr/bin:/bin (as on a real
    // machine). A host without them cannot show a battery or a connection whatever the mock bus carries (the bar then says
    // "NetworkManager unavailable"), so the test says so at once instead of timing out after 25 s.
    let missing: Vec<&str> = ["/usr/bin/upower", "/usr/bin/nmcli"].into_iter().filter(|p| !std::path::Path::new(p).exists()).collect();
    if !missing.is_empty() {
        eprintln!("SKIPPED (this host has no {}: the bar reads UPower and NetworkManager through them; run on a host that has the upower and network-manager packages)", missing.join(" and "));
        return;
    }
    let mock = MockBus::start();
    let sys_net = tempfile::tempdir().unwrap();
    let mut live = Live::new(&mock.address(), sys_net.path());
    live.settle(7000);
    let clock = live.clock_x();
    // the Power button is always there (the session menu); with a battery its name says the charge ("Battery, 63 percent, discharging, ...")
    let charge = |l: &mut Live| l.buttons().into_iter().find(|(n, _)| (n.starts_with("Power") || n.starts_with("Battery")) && (n.contains('%') || n.contains(" percent")));
    assert!(charge(&mut live).is_none(), "no charge on a machine with no battery: {:?}", live.buttons());
    eprintln!("BL2141 start: {:?}", live.buttons());
    let before_net = live.buttons();

    // a battery appears in UPower
    mock.python(r#"
up = dbus.Interface(bus.get_object("org.freedesktop.UPower", "/org/freedesktop/UPower"), "org.freedesktop.DBus.Mock")
up.AddDischargingBattery("mock_BAT", "Fixture battery", 63.0, 7200)
up.SetupDisplayDevice(2, 2, 63.0, 30.0, 50.0, 10.0, 7200, 0, True, "battery-good-symbolic", 1)
# a laptop's display device is a power supply whose charge counts (the CLI says "should be ignored" for a level-based one)
d = dbus.Interface(bus.get_object("org.freedesktop.UPower", "/org/freedesktop/UPower/devices/DisplayDevice"), "org.freedesktop.DBus.Mock")
d.AddProperty("org.freedesktop.UPower.Device", "PowerSupply", dbus.Boolean(True))
d.AddProperty("org.freedesktop.UPower.Device", "BatteryLevel", dbus.UInt32(1))
"#);
    live.wait_status("the battery's charge shows", |l| charge(l).is_some());
    live.settle(300);
    let with_battery = live.buttons();
    eprintln!("BL2141 with battery: {with_battery:?}");
    assert_eq!(live.clock_x(), clock, "the clock did not move when the battery came");
    let battery = charge(&mut live).unwrap().0;
    assert!(battery.contains("63"), "the item says the charge: {battery}");
    let _ = before_net;
    // its popover shows the state: the power modes for a machine with a battery
    let (_, bx) = with_battery.iter().find(|(n, _)| *n == battery).unwrap().clone();
    live.click_bar(bx + 8.0);
    live.wait(|l| l.has("sankasi-battery-menu"));
    // the bar publishes its tree on a timer, so the popover's rows follow the popover by a moment: wait for them
    live.wait_status("the battery popover's rows", |l| l.rows().iter().any(|r| r.contains("Power mode") || r.contains("Power profile")));
    let rows = live.rows();
    assert!(rows.iter().any(|r| r.contains("Power mode") || r.contains("Power profile")), "the battery popover offers the power profiles (once called modes): {rows:?}");
    live.socket.unfocus_top_bar(&mut live.state);
    live.wait(|l| !l.has("sankasi-battery-menu"));

    // the battery goes away again
    mock.python(r#"
up = dbus.Interface(bus.get_object("org.freedesktop.UPower", "/org/freedesktop/UPower"), "org.freedesktop.DBus.Mock")
up.SetupDisplayDevice(0, 0, 0.0, 0.0, 0.0, 0.0, 0, 0, False, "", 0)
"#);
    live.wait_status("the battery's charge goes", |l| charge(l).is_none());
    live.settle(300);
    assert_eq!(live.clock_x(), clock, "the clock did not move when the battery went");

    // an Ethernet cable is plugged in: NetworkManager has an active wired connection
    mock.python(r#"
nm = dbus.Interface(bus.get_object("org.freedesktop.NetworkManager", "/org/freedesktop/NetworkManager"), "org.freedesktop.DBus.Mock")
dev = nm.AddEthernetDevice("mock_eth0", "eth0", 100)
settings = dbus.Interface(bus.get_object("org.freedesktop.NetworkManager", "/org/freedesktop/NetworkManager/Settings"), "org.freedesktop.NetworkManager.Settings")
conn = settings.SettingsAddConnection({"connection": {"id": "Wired connection 1", "uuid": "11111111-2222-3333-4444-555555555555", "type": "802-3-ethernet"}})
nm.AddActiveConnection([dev], conn, "/", "wired1", 2)
"#);
    for args in [vec!["-t", "-f", "STATE", "general"], vec!["-t", "-f", "NAME,TYPE,DEVICE", "connection", "show", "--active"], vec!["-t", "-f", "TYPE,STATE", "dev"]] {
        eprintln!("BL2141 nmcli {args:?}: {}", String::from_utf8_lossy(&Command::new("nmcli").args(&args).env("NMCLI_NO_WARN", "1").env("DBUS_SYSTEM_BUS_ADDRESS", mock.address()).output().unwrap().stdout));
    }
    live.settle(7000);
    let wx = live.buttons().into_iter().find(|(n, _)| n.starts_with("Wi-Fi") || n.contains("Network") || n.contains("Ethernet")).unwrap().1;
    live.click_bar(wx + 8.0);
    live.settle(1500);
    eprintln!("BL2141 popover rows after ethernet: {:?}", live.rows());
    live.socket.unfocus_top_bar(&mut live.state);
    live.settle(500);
    live.wait_status("the network item says Ethernet", |l| l.buttons().iter().any(|(n, _)| n.to_lowercase().contains("ethernet") || n.starts_with("Network")));
    eprintln!("BL2141 ethernet: {:?}", live.buttons());
    assert_eq!(live.clock_x(), clock, "the clock did not move when Ethernet came");
    let eth = live.buttons().into_iter().find(|(n, _)| n.to_lowercase().contains("ethernet")).unwrap();
    // and unplugged
    mock.python(r#"
nm = dbus.Interface(bus.get_object("org.freedesktop.NetworkManager", "/org/freedesktop/NetworkManager"), "org.freedesktop.DBus.Mock")
nm.RemoveActiveConnection("/org/freedesktop/NetworkManager/Devices/mock_eth0", "/org/freedesktop/NetworkManager/ActiveConnection/wired1")
nm.SetDeviceDisconnected("/org/freedesktop/NetworkManager/Devices/mock_eth0")
"#);
    live.wait_status("the network item no longer says Ethernet", |l| !l.buttons().iter().any(|(n, _)| n.to_lowercase().contains("ethernet")));
    assert_eq!(live.clock_x(), clock, "the clock did not move when Ethernet went");
    eprintln!("BL2141: Ethernet item was {eth:?}");
}
