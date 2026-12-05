//! Actual NetworkManager D-Bus protocol, actual pane paints/hits, private bus only.
use crate::{network, panels::hits::Act};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
const ROOT: &str = "/org/freedesktop/NetworkManager";
const WIFI: &str = "/org/freedesktop/NetworkManager/Devices/1";
const WIRED: &str = "/org/freedesktop/NetworkManager/Devices/2";
const PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/1";
const WIRED_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/2";
const ACTIVE: &str = "/org/freedesktop/NetworkManager/ActiveConnection/1";
const SECURE: &str = "Office:雪";
type Settings = HashMap<String, HashMap<String, OwnedValue>>;
fn path(p: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(p).unwrap()
}
fn ap(i: usize) -> OwnedObjectPath {
    path(&format!("{ROOT}/AccessPoint/{i}"))
}
fn val(v: Value<'_>) -> OwnedValue {
    v.try_to_owned().unwrap()
}
#[derive(Default)]
struct NmState {
    radio: bool,
    active: Option<usize>,
    saved: bool,
    reject: bool,
    no_wifi: bool,
    wired: bool,
    wired_reject: bool,
    calls: Vec<String>,
    password: Option<String>,
}
type Shared = Arc<Mutex<NmState>>;
struct Manager(Shared);
#[zbus::interface(name = "org.freedesktop.NetworkManager")]
impl Manager {
    fn get_devices(&self) -> Vec<OwnedObjectPath> {
        if self.0.lock().unwrap().no_wifi {
            vec![path(WIRED)]
        } else {
            vec![path(WIFI), path(WIRED)]
        }
    }
    #[zbus(property)]
    fn wireless_enabled(&self) -> bool {
        self.0.lock().unwrap().radio
    }
    #[zbus(property)]
    fn set_wireless_enabled(&mut self, on: bool) {
        let mut s = self.0.lock().unwrap();
        s.radio = on;
        if !on {
            s.active = None;
        }
        s.calls.push(format!("Radio:{on}"));
    }
    fn add_and_activate_connection(
        &self,
        settings: Settings,
        device: OwnedObjectPath,
        specific_object: OwnedObjectPath,
    ) -> zbus::fdo::Result<(OwnedObjectPath, OwnedObjectPath)> {
        assert_eq!(device, path(WIFI));
        let mut s = self.0.lock().unwrap();
        s.calls.push("AddAndActivateConnection".into());
        if s.reject {
            return Err(zbus::fdo::Error::AccessDenied("denied".into()));
        }
        let ssid: Vec<u8> = settings["802-11-wireless"]["ssid"]
            .try_clone()
            .unwrap()
            .try_into()
            .unwrap();
        assert_eq!(
            ssid,
            if specific_object == ap(1) {
                SECURE.as_bytes()
            } else {
                b"Guest Wi-Fi"
            }
        );
        assert_eq!(
            String::try_from(settings["ipv4"]["method"].try_clone().unwrap()).unwrap(),
            "auto"
        );
        s.password = settings
            .get("802-11-wireless-security")
            .and_then(|g| g.get("psk"))
            .map(|v| String::try_from(v.try_clone().unwrap()).unwrap());
        s.active = Some(if specific_object == ap(1) { 1 } else { 2 });
        if s.active == Some(1) {
            s.saved = true;
        }
        Ok((path(PROFILE), path(ACTIVE)))
    }
    fn activate_connection(
        &self,
        connection: OwnedObjectPath,
        device: OwnedObjectPath,
        specific_object: OwnedObjectPath,
    ) -> OwnedObjectPath {
        assert_eq!(connection, path(PROFILE));
        assert_eq!(device, path(WIFI));
        assert_eq!(specific_object, ap(1));
        let mut s = self.0.lock().unwrap();
        s.active = Some(1);
        s.calls.push("ActivateConnection".into());
        path(ACTIVE)
    }
}
struct Device {
    state: Shared,
    wifi: bool,
}
#[zbus::interface(name = "org.freedesktop.NetworkManager.Device")]
impl Device {
    #[zbus(property)]
    fn device_type(&self) -> u32 {
        if self.wifi {
            2
        } else {
            1
        }
    }
    #[zbus(property)]
    fn state(&self) -> u32 {
        let s = self.state.lock().unwrap();
        if if self.wifi {
            s.active.is_some()
        } else {
            s.wired
        } {
            100
        } else {
            30
        }
    }
    #[zbus(property)]
    fn interface(&self) -> String {
        if self.wifi { "wlan-test" } else { "eth-test" }.into()
    }
    #[zbus(property)]
    fn ip4_config(&self) -> OwnedObjectPath {
        path(&format!("{ROOT}/IP4Config/1"))
    }
    fn disconnect(&self) {
        assert!(self.wifi, "must never disconnect wired device");
        let mut s = self.state.lock().unwrap();
        s.active = None;
        s.calls.push("Disconnect".into());
    }
}
struct Wireless(Shared);
#[zbus::interface(name = "org.freedesktop.NetworkManager.Device.Wireless")]
impl Wireless {
    fn get_all_access_points(&self) -> Vec<OwnedObjectPath> {
        if self.0.lock().unwrap().radio {
            vec![ap(1), ap(2), ap(3)]
        } else {
            vec![]
        }
    }
    fn request_scan(&self, _options: HashMap<String, OwnedValue>) {
        self.0.lock().unwrap().calls.push("RequestScan".into());
    }
    #[zbus(property)]
    fn active_access_point(&self) -> OwnedObjectPath {
        self.0
            .lock()
            .unwrap()
            .active
            .map(ap)
            .unwrap_or_else(|| path("/"))
    }
}
struct Wired;
#[zbus::interface(name = "org.freedesktop.NetworkManager.Device.Wired")]
impl Wired {
    #[zbus(property)]
    fn speed(&self) -> u32 {
        1000
    }
}
struct AccessPoint(usize);
#[zbus::interface(name = "org.freedesktop.NetworkManager.AccessPoint")]
impl AccessPoint {
    #[zbus(property)]
    fn ssid(&self) -> Vec<u8> {
        if self.0 == 1 {
            SECURE.as_bytes()
        } else {
            b"Guest Wi-Fi"
        }
        .to_vec()
    }
    #[zbus(property)]
    fn strength(&self) -> u8 {
        match self.0 {
            1 => 87,
            2 => 54,
            _ => 18,
        }
    }
    #[zbus(property)]
    fn flags(&self) -> u32 {
        if self.0 == 1 {
            1
        } else {
            0
        }
    }
    #[zbus(property)]
    fn wpa_flags(&self) -> u32 {
        0
    }
    #[zbus(property)]
    fn rsn_flags(&self) -> u32 {
        if self.0 == 1 {
            0x100
        } else {
            0
        }
    }
}
struct Profiles(Shared);
#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings")]
impl Profiles {
    fn list_connections(&self) -> Vec<OwnedObjectPath> {
        let mut v = vec![path(WIRED_PROFILE)];
        if self.0.lock().unwrap().saved {
            v.push(path(PROFILE));
        }
        v
    }
}
struct Profile(Shared);
#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl Profile {
    fn get_settings(&self) -> Settings {
        HashMap::from([
            (
                "connection".into(),
                HashMap::from([(
                    "id".into(),
                    val(Value::from("Renamed profile, not the SSID")),
                )]),
            ),
            (
                "802-11-wireless".into(),
                HashMap::from([("ssid".into(), val(Value::from(SECURE.as_bytes().to_vec())))]),
            ),
        ])
    }
    fn update(&self, settings: Settings) {
        let mut state = self.0.lock().unwrap();
        state.password = Some(
            String::try_from(
                settings["802-11-wireless-security"]["psk"]
                    .try_clone()
                    .unwrap(),
            )
            .unwrap(),
        );
        state.calls.push("Update".into());
    }
    fn delete(&self) {
        let mut s = self.0.lock().unwrap();
        s.saved = false;
        s.calls.push("Delete".into());
    }
}
struct WiredProfile(Shared);
#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl WiredProfile {
    fn get_settings(&self) -> Settings {
        HashMap::from([
            ("connection".into(), HashMap::from([("id".into(), val(Value::from("Wired connection 1"))), ("type".into(), val(Value::from("802-3-ethernet")))])),
            ("ipv4".into(), HashMap::from([("method".into(), val(Value::from("auto")))])),
        ])
    }
    fn update(&self, settings: Settings) -> zbus::fdo::Result<()> {
        let mut s = self.0.lock().unwrap();
        if s.wired_reject {
            return Err(zbus::fdo::Error::AccessDenied("the profile is read-only".into()));
        }
        let ip = &settings["ipv4"];
        let method = String::try_from(ip["method"].try_clone().unwrap()).unwrap();
        let mut line = format!("UpdateWired {method}");
        if let Some(list) = ip.get("address-data") {
            let list = Vec::<HashMap<String, OwnedValue>>::try_from(list.try_clone().unwrap()).unwrap();
            let a = String::try_from(list[0]["address"].try_clone().unwrap()).unwrap();
            let p = u32::try_from(list[0]["prefix"].try_clone().unwrap()).unwrap();
            line += &format!(" {a}/{p}");
        }
        if let Some(g) = ip.get("gateway") {
            line += &format!(" gw={}", String::try_from(g.try_clone().unwrap()).unwrap());
        }
        s.calls.push(line);
        Ok(())
    }
}
struct Ip;
#[zbus::interface(name = "org.freedesktop.NetworkManager.IP4Config")]
impl Ip {
    #[zbus(property)]
    fn address_data(&self) -> Vec<HashMap<String, OwnedValue>> {
        vec![HashMap::from([(
            "address".into(),
            val(Value::from("192.0.2.42")),
        )])]
    }
}

struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Bus {
    _child: Daemon,
    stop: mpsc::Sender<()>,
    thread: Option<std::thread::JoinHandle<()>>,
    state: Shared,
}
impl Bus {
    fn new(no_wifi: bool) -> Self {
        let mut child = Daemon(
            Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address=1"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .expect("dbus-daemon is required"),
        );
        let mut address = String::new();
        BufReader::new(child.0.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_string();
        let state = Arc::new(Mutex::new(NmState {
            radio: true,
            no_wifi,
            ..Default::default()
        }));
        let (stop, receiver) = mpsc::channel();
        let (ready, wait) = mpsc::channel();
        let shared = state.clone();
        let addr = address.clone();
        let thread = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let mut builder = zbus::connection::Builder::address(addr.as_str())
                        .unwrap()
                        .name("org.freedesktop.NetworkManager")
                        .unwrap()
                        .serve_at(ROOT, Manager(shared.clone()))
                        .unwrap()
                        .serve_at(
                            WIFI,
                            Device {
                                state: shared.clone(),
                                wifi: true,
                            },
                        )
                        .unwrap()
                        .serve_at(WIFI, Wireless(shared.clone()))
                        .unwrap()
                        .serve_at(
                            WIRED,
                            Device {
                                state: shared.clone(),
                                wifi: false,
                            },
                        )
                        .unwrap()
                        .serve_at(WIRED, Wired)
                        .unwrap()
                        .serve_at(format!("{ROOT}/Settings"), Profiles(shared.clone()))
                        .unwrap()
                        .serve_at(PROFILE, Profile(shared.clone()))
                        .unwrap()
                        .serve_at(WIRED_PROFILE, WiredProfile(shared.clone()))
                        .unwrap()
                        .serve_at(format!("{ROOT}/IP4Config/1"), Ip)
                        .unwrap();
                    for i in 1..=3 {
                        builder = builder.serve_at(ap(i), AccessPoint(i)).unwrap();
                    }
                    let _service = builder.build().await.unwrap();
                    ready.send(()).unwrap();
                    loop {
                        match receiver.try_recv() {
                            Ok(()) | Err(mpsc::TryRecvError::Disconnected) => break,
                            Err(mpsc::TryRecvError::Empty) => {
                                tokio::time::sleep(sankasi_test_timing::scaled(Duration::from_millis(10))).await
                            }
                        }
                    }
                });
        });
        wait.recv_timeout(sankasi_test_timing::scaled(Duration::from_secs(5))).unwrap();
        network::remove_fake();
        network::join::cancel();
        network::use_test_bus(Some(address));
        let bus = Self {
            _child: child,
            stop,
            thread: Some(thread),
            state,
        };
        wait_for(|s| s.available && !s.pending);
        bus
    }
}
impl Drop for Bus {
    fn drop(&mut self) {
        network::join::cancel();
        network::use_test_bus(None);
        let _ = self.stop.send(());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
fn wait_for(test: impl Fn(&network::Snapshot) -> bool) -> network::Snapshot {
    let until = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(8));
    loop {
        network::poll(true);
        let snapshot = network::pane_snapshot();
        if test(&snapshot) {
            return snapshot;
        }
        assert!(
            Instant::now() < until,
            "network state did not settle: {:?}",
            snapshot.message
        );
        std::thread::sleep(Duration::from_millis(15));
    }
}
// BL1267: paint the opening frame and its endpoint before activating revealed
// controls. Keep the normal-motion path and all existing action assertions.
fn settle_network_frame(state: &crate::state::SettingsState) {
    let now = crate::panels::users_motion::now();
    crate::panels::users_motion::begin_frame(now);
    crate::pane_clicks::redraw(state);
    crate::panels::users_motion::begin_frame(now + Duration::from_millis(140));
    crate::pane_clicks::redraw(state);
}
fn click(state: &mut crate::state::SettingsState, act: Act) {
    settle_network_frame(state);
    assert!(crate::pane_clicks::click(state, &act), "missing {act:?}");
}

#[test]
fn bl597_real_dbus_scan_paint_connect_password_disconnect_saved_profile_and_radio() {
    let bus = Bus::new(false);
    let snapshot = network::pane_snapshot();
    assert_eq!(
        snapshot.networks.len(),
        2,
        "deduplicate APs by SSID/security"
    );
    assert_eq!(
        (
            &snapshot.networks[0].ssid,
            snapshot.networks[0].signal_strength
        ),
        (&SECURE.to_string(), 87)
    );
    let mut state = crate::pane_clicks::open("Network");
    let scans = bus
        .state
        .lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| c.as_str() == "RequestScan")
        .count();
    click(&mut state, Act::WifiRefresh);
    wait_for(|s| !s.pending);
    assert!(
        bus.state
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|c| c.as_str() == "RequestScan")
            .count()
            > scans
    );
    click(&mut state, Act::WifiConnect("Guest Wi-Fi".into()));
    wait_for(|s| s.status.connected_ssid.as_deref() == Some("Guest Wi-Fi") && !s.pending);
    assert_eq!(
        network::get_status().ip_address.as_deref(),
        Some("192.0.2.42")
    );
    click(&mut state, Act::WifiDisconnect);
    wait_for(|s| s.status.connected_ssid.is_none() && !s.pending);
    click(&mut state, Act::WifiJoin(SECURE.into()));
    state.input_text("private-test-password");
    let shown = network::join::display().unwrap();
    assert!(!shown.1.contains("private-test-password"));
    assert_eq!(shown.1.chars().count(), 21);
    crate::pane_clicks::redraw(&state);
    assert!(!format!("{:?}", crate::panels::hits::all()).contains("private-test-password"));
    click(&mut state, Act::WifiJoinSubmit);
    wait_for(|s| s.status.connected_ssid.as_deref() == Some(SECURE) && !s.pending);
    assert!(network::join::display().is_none());
    assert_eq!(
        bus.state.lock().unwrap().password.as_deref(),
        Some("private-test-password")
    );
    assert!(
        network::saved_networks().contains(&SECURE.into()),
        "saved profile must use SSID bytes, not its renamed ID"
    );
    click(&mut state, Act::WifiDisconnect);
    wait_for(|s| s.status.connected_ssid.is_none() && !s.pending);
    click(&mut state, Act::WifiConnect(SECURE.into()));
    wait_for(|s| s.status.connected_ssid.as_deref() == Some(SECURE) && !s.pending);
    assert!(bus
        .state
        .lock()
        .unwrap()
        .calls
        .contains(&"ActivateConnection".into()));
    click(&mut state, Act::WifiJoin(SECURE.into()));
    state.input_text("replacement-password");
    click(&mut state, Act::WifiJoinSubmit);
    wait_for(|s| s.status.connected_ssid.as_deref() == Some(SECURE) && !s.pending);
    assert_eq!(
        bus.state.lock().unwrap().password.as_deref(),
        Some("replacement-password")
    );
    assert!(bus.state.lock().unwrap().calls.contains(&"Update".into()));
    click(&mut state, Act::WifiToggle);
    wait_for(|s| !s.status.wifi_enabled && !s.pending);
    assert!(network::scan_wifi().is_empty());
    click(&mut state, Act::WifiToggle);
    wait_for(|s| s.status.wifi_enabled && !s.pending);
    click(&mut state, Act::WifiForget(SECURE.into()));
    wait_for(|s| s.saved.is_empty() && !s.pending);
    assert!(bus.state.lock().unwrap().calls.contains(&"Delete".into()));
}

#[test]
fn bl597_dbus_failure_is_visible_without_optimistic_connection() {
    let bus = Bus::new(false);
    bus.state.lock().unwrap().reject = true;
    let mut state = crate::pane_clicks::open("Network");
    click(&mut state, Act::WifiConnect("Guest Wi-Fi".into()));
    let result =
        wait_for(|s| s.message.as_deref().is_some_and(|m| m.contains("failed")) && !s.pending);
    assert!(result.status.connected_ssid.is_none());
    assert!(result.available);
    assert_eq!(bus.state.lock().unwrap().active, None);
    let until = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(8));
    while !network::poll(false) {
        assert!(
            Instant::now() < until,
            "periodic status poll did not arrive"
        );
        std::thread::sleep(Duration::from_millis(15));
    }
    assert!(
        network::pane_snapshot().message.unwrap().contains("failed"),
        "background polling must not erase an action failure"
    );
    click(&mut state, Act::WifiRefresh);
    wait_for(|s| !s.pending && s.message.is_none());
}

#[test]
fn bl597_pane_pixels_show_real_signal_bars_labels_and_deliberate_empty_state() {
    let bus = Bus::new(false);
    for scale in [1.0, 1.25, 2.0] {
        for theme in [
            sankasi_ui::theme::Theme::dark(),
            sankasi_ui::theme::Theme::light(),
        ] {
            let mut state = crate::pane_clicks::open("Network");
            let mut image = sankasi_toolkit::render::Renderer::new_scaled_f(1100, 900, scale);
            image.clear(theme.bg);
            state.draw_active_panel(
                &mut image,
                &theme,
                &mut sankasi_toolkit::text::FontCache::new(13.),
                272,
                16,
                764,
            );
            let rect = crate::panels::hits::all()
                .into_iter()
                .find(|h| h.act == Act::WifiJoin(SECURE.into()))
                .unwrap();
            let pixels = image.pixels();
            let width = image.size_px().0;
            let sample = |x: i32, y: i32| {
                pixels[((y as f32 * scale).floor() as u32 * width
                    + (x as f32 * scale).floor() as u32) as usize]
                    & 0x00ffffff
            };
            let fg = theme.token("fg").unwrap_or([220, 220, 220]);
            let fg = ((fg[0] as u32) << 16) | ((fg[1] as u32) << 8) | fg[2] as u32;
            for bar in 0..4 {
                assert_eq!(
                    // BL3096: 4 px bars on a 6 px pitch (they were 5 on 7)
                    sample(rect.x + 13 + bar * 6, rect.y + 27),
                    fg,
                    "real signal bar {bar} at {scale}x"
                );
            }
            let guest = crate::panels::hits::all()
                .into_iter()
                .find(|h| h.act == Act::WifiConnect("Guest Wi-Fi".into()))
                .unwrap();
            let border = theme.token("border").unwrap_or([41, 46, 54]);
            let border = ((border[0] as u32) << 16) | ((border[1] as u32) << 8) | border[2] as u32;
            assert_eq!(
                sample(guest.x + 13 + 3 * 6, guest.y + 27),
                border,
                "weak network's fourth bar stays muted"
            );
            assert_eq!(
                sample(guest.x + 13 + 2 * 6, guest.y + 27),
                fg,
                "54% signal fills three bars"
            );
            save_evidence(
                &image,
                &format!(
                    "network-{}-{scale}.png",
                    if theme.dark { "dark" } else { "light" }
                ),
            );
            let start = rect.x + 52;
            let end = rect.x + 210;
            let text_pixels = (rect.y + 3..rect.y + 25)
                .flat_map(|y| (start..end).map(move |x| (x, y)))
                .filter(|&(x, y)| sample(x, y) == fg)
                .count();
            assert!(text_pixels > 10, "SSID glyphs must actually be painted");
            click(&mut state, Act::WifiConnect("Guest Wi-Fi".into()));
            wait_for(|s| s.status.connected_ssid.is_some() && !s.pending);
            crate::pane_clicks::redraw(&state);
            assert!(crate::panels::hits::centre_of(&Act::WifiDisconnect).is_some());
            click(&mut state, Act::WifiDisconnect);
            wait_for(|s| s.status.connected_ssid.is_none() && !s.pending);
        }
    }
    drop(bus);
    let _empty = Bus::new(true);
    let snapshot = network::pane_snapshot();
    assert!(!snapshot.adapter);
    assert!(!snapshot.status.wifi_enabled);
    let state = crate::pane_clicks::open("Network");
    crate::pane_clicks::redraw(&state);
    assert!(crate::panels::hits::all()
        .iter()
        .all(|h| !matches!(h.act, Act::WifiToggle | Act::WifiConnect(_))));
}

fn save_evidence(image: &sankasi_toolkit::render::Renderer, name: &str) {
    let root = std::env::temp_dir().join(format!("bl597-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let rgb: Vec<u8> = image
        .pixels()
        .iter()
        .flat_map(|p| {
            [
                ((p >> 16) & 255) as u8,
                ((p >> 8) & 255) as u8,
                (p & 255) as u8,
            ]
        })
        .collect();
    let (w, h) = image.size_px();
    image::save_buffer(root.join(name), &rgb, w, h, image::ColorType::Rgb8).unwrap();
    eprintln!("BL597 evidence {}", root.display());
}

#[test]
fn bl597_password_pixels_are_masked_and_error_state_is_a_real_card() {
    let _bus = Bus::new(false);
    let mut state = crate::pane_clicks::open("Network");
    click(&mut state, Act::WifiJoin(SECURE.into()));
    state.input_text("secret-value");
    let paint = |state: &crate::state::SettingsState| {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut image = sankasi_toolkit::render::Renderer::new(1100, 900);
        image.clear(theme.bg);
        state.draw_active_panel(
            &mut image,
            &theme,
            &mut sankasi_toolkit::text::FontCache::new(13.),
            272,
            16,
            764,
        );
        image
    };
    settle_network_frame(&state);
    let first = paint(&state);
    network::join::cancel();
    network::join::begin(SECURE);
    state.input_text("other-value!");
    let second = paint(&state);
    assert!(
        first.pixels() == second.pixels(),
        "equal-length credentials must paint the same bullets"
    );
    save_evidence(&first, "password-masked.png");
    let (role, name) = crate::a11y_tree::describe(&Act::WifiPassword);
    assert_eq!(role, sankasi_toolkit::focus::Role::TextField);
    assert!(name.contains("hidden"));
    assert!(!format!("{:?}", crate::panels::hits::all()).contains("secret-value"));
    network::join::cancel();
    network::use_test_bus(Some("unix:path=/tmp/bl597-deliberately-missing-bus".into()));
    let unavailable = wait_for(|s| !s.available && !s.pending && s.message.is_some());
    assert!(unavailable.networks.is_empty());
    let offline = paint(&state);
    save_evidence(&offline, "network-unavailable.png");
    assert!(
        offline.pixels() != first.pixels(),
        "a real unavailable state replaces the SSID/credential pane"
    );
    assert!(crate::panels::hits::centre_of(&Act::WifiRefresh).is_some());
    assert!(crate::panels::hits::centre_of(&Act::WifiToggle).is_none());
}

#[test]
fn bl597_wired_only_bus_keeps_status_and_has_no_nonfunctional_wifi_actions() {
    let bus = Bus::new(true);
    bus.state.lock().unwrap().wired = true;
    network::refresh().unwrap();
    let status = wait_for(|s| s.status.wired_connected && !s.pending).status;
    assert_eq!(status.wired_interface.as_deref(), Some("eth-test"));
    assert_eq!(status.wired_ip.as_deref(), Some("192.0.2.42"));
    assert_eq!(status.wired_speed, Some(1000));
    let state = crate::pane_clicks::open("Network");
    let theme = sankasi_ui::theme::Theme::dark();
    let mut image = sankasi_toolkit::render::Renderer::new(1100, 900);
    image.clear(theme.bg);
    state.draw_active_panel(
        &mut image,
        &theme,
        &mut sankasi_toolkit::text::FontCache::new(13.),
        272,
        16,
        764,
    );
    save_evidence(&image, "wired-no-wifi.png");
    assert!(crate::panels::hits::all()
        .iter()
        .all(|h| !matches!(h.act, Act::WifiToggle | Act::WifiConnect(_))));
}

#[test]
fn bl1735_wired_configure_writes_manual_ipv4_validates_and_reverts_a_refused_write() {
    use crate::network::wired::{self, Field};
    let bus = Bus::new(false);
    wired::open();
    assert!(wired::is_open());
    let (cfg, _, error) = wired::view();
    assert!(!cfg.manual && error.is_none(), "automatic to begin with: {error:?}");
    let enter = |field: Field, text: &str| {
        wired::begin_edit(field);
        // clear what is there, then type
        while wired::view().1.map(|(_, t)| !t.is_empty()).unwrap_or(false) {
            assert!(wired::key(14));
        }
        for c in text.chars() {
            assert!(wired::typing(c));
        }
        wired::key(28);
    };
    // Manual with 10.10.0.50/24 gateway 10.10.0.1
    wired::toggle_method().unwrap();
    enter(Field::Address, "10.10.0.50");
    enter(Field::Prefix, "24");
    enter(Field::Gateway, "10.10.0.1");
    assert_eq!(wired::view().2, None);
    let calls = bus.state.lock().unwrap().calls.clone();
    assert!(calls.iter().any(|c| c == "UpdateWired manual 10.10.0.50/24 gw=10.10.0.1"), "{calls:?}");
    // an invalid prefix is rejected with the message, nothing is written, the field keeps its value
    let before = bus.state.lock().unwrap().calls.len();
    enter(Field::Prefix, "33");
    let (cfg, editing, error) = wired::view();
    assert_eq!(cfg.prefix, "24");
    assert!(editing.is_none());
    assert!(error.unwrap().contains("1 to 32"));
    assert_eq!(bus.state.lock().unwrap().calls.len(), before, "an invalid value is never sent");
    // the owner refuses a write: the field reverts and says why
    bus.state.lock().unwrap().wired_reject = true;
    enter(Field::Gateway, "10.10.0.254");
    let (cfg, editing, error) = wired::view();
    assert_eq!(cfg.gateway, "10.10.0.1", "the refused field reverts");
    assert!(editing.is_none());
    let why = error.expect("a reason is shown");
    assert!(why.contains("refused") && why.contains("read-only"), "{why}");
    wired::close();
}

#[test]
fn bl1735_the_network_pane_offers_configure_on_a_wired_connection_and_opens_the_fields() {
    use crate::panels::hits;
    let wired_up = network::Snapshot {
        status: network::NetworkStatus { wired_connected: true, wired_interface: Some("enp3s0".into()), wired_ip: Some("192.0.2.42".into()), ..Default::default() },
        adapter: true,
        available: true,
        ..Default::default()
    };
    network::set_test_snapshot(Some(wired_up));
    let draw = || {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut buf = sankasi_toolkit::render::Renderer::new(900, 900);
        buf.clear(theme.bg);
        hits::clear();
        crate::panels::draw_network_snapshot(&mut buf, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), 272, 16, 596, network::pane_snapshot());
    };
    network::wired::close();
    draw();
    assert!(hits::all().iter().any(|h| h.act == Act::WiredConfigure), "Configure is offered");
    assert!(!hits::all().iter().any(|h| matches!(h.act, Act::WiredField(_))), "closed: no fields");
    hits::perform(&Act::WiredConfigure).ok();
    draw();
    let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
    assert!(acts.contains(&Act::WiredMethod));
    assert!(acts.contains(&Act::WiredField(network::wired::Field::Dns)), "DNS is editable in Automatic");
    assert!(!acts.contains(&Act::WiredField(network::wired::Field::Address)), "address is fixed while Automatic");
    network::wired::close();
    network::set_test_snapshot(None);
}
