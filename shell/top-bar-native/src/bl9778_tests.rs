//! BL9778 (PC5 idle, owner: "when idle, CPU should be ~0"): the bar used 6-7 % CPU doing nothing. Its 100 ms tray timer ran
//! `wpctl get-volume` 10 times a second (BL9656), the host-status worker ran six nmcli and an upower every 2 s, the tray host
//! fetched every item's icons again on each of the session bus's ~18 NameOwnerChanged a second, and the worker's wait woke
//! every 20 ms.
use std::time::Duration;

#[test]
fn bl9778_the_volume_is_read_on_a_pipewire_change_not_every_tick() {
    use crate::dbus::volume_reread_due;
    // the first look reads
    assert!(volume_reread_due(false, true, None));
    let ago = |ms: u64, worked: bool| Some((Duration::from_millis(ms), worked));
    // with the pw-dump monitor: nothing changed, nothing read (BL9862), however long ago the last read was
    assert!(!volume_reread_due(false, true, ago(100, true)));
    assert!(!volume_reread_due(false, true, ago(3_600_000, true)));
    // a read that failed (WirePlumber was starting) is tried again after 30 s
    assert!(!volume_reread_due(false, true, ago(29_000, false)));
    assert!(volume_reread_due(false, true, ago(30_000, false)));
    // a PipeWire change (a volume key, Settings, pactl) reads at once
    assert!(volume_reread_due(true, true, ago(100, true)));
    // without the monitor: every 2 s, not every 100 ms tick
    assert!(!volume_reread_due(false, false, ago(100, true)));
    assert!(volume_reread_due(false, false, ago(2_000, true)));
}

/// BL9862 (PC5: about 8 `wpctl get-volume` a second, for ever): the bar's own read is a PipeWire client that comes and goes. The
/// shapes are PC5's `pw-dump -m` output.
#[test]
fn bl9862_the_bars_own_wpctl_does_not_ask_for_another_read() {
    let mut reg = crate::privacy::Registry::default();
    let mut asks = |json: &str| reg.apply(&serde_json::from_str(json).unwrap());
    assert!(asks(r#"[{"id":39,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Audio/Sink"},"params":{}}},
        {"id":89,"type":"PipeWire:Interface:Device","info":{"props":{"media.class":"Audio/Device"}}},
        {"id":50,"type":"PipeWire:Interface:Node","info":{"state":"idle","props":{"media.class":"Stream/Output/Audio"}}}]"#), "the first array");
    for _ in 0..3 {
        assert!(!asks(r#"[{"id":112,"type":"PipeWire:Interface:Client","info":{"change-mask":["props"],"props":{"application.name":"wpctl"}}}]"#));
        assert!(!asks(r#"[{"id":112,"info":null}]"#), "a removed client has no type of its own");
    }
    // an app's stream starting or stopping is not the output's volume
    assert!(!asks(r#"[{"id":50,"type":"PipeWire:Interface:Node","info":{"change-mask":["state"],"state":"running"}}]"#));
    // what changes it: the output (the update may leave its props out), its device's route, the default output, an output going
    assert!(asks(r#"[{"id":39,"type":"PipeWire:Interface:Node","info":{"change-mask":["params"],"params":{"Props":[{"mute":true}]}}}]"#));
    assert!(asks(r#"[{"id":89,"type":"PipeWire:Interface:Device","info":{"change-mask":["params"],"params":{"Route":[]}}}]"#));
    assert!(asks(r#"[{"id":40,"type":"PipeWire:Interface:Metadata","metadata":[{"subject":0,"key":"default.audio.sink"}]}]"#));
    assert!(asks(r#"[{"id":39,"info":null}]"#));
}

#[test]
fn bl9778_the_host_status_follows_signals_with_a_slow_fallback() {
    assert_eq!(crate::dbus::host_poll_ms(true), 30_000);
    assert_eq!(crate::dbus::host_poll_ms(false), 2_000, "without the system-bus watcher it polls as before (BL3440)");
}

#[test]
fn bl9778_only_a_tray_items_own_bus_name_refreshes_the_tray() {
    use crate::sni_host::owner_change_matters;
    let keys = vec![":1.42/StatusNotifierItem".to_string(), "org.kde.StatusNotifierItem-777-1/StatusNotifierItem".to_string()];
    assert!(owner_change_matters(":1.42", &keys), "an item's app went");
    assert!(owner_change_matters("org.kde.StatusNotifierItem-777-1", &keys));
    assert!(!owner_change_matters(":1.309526", &keys), "a short-lived client of someone else's is nothing to the tray");
    assert!(!owner_change_matters(":1.4", &keys), "no prefix match");
}

#[test]
fn bl9778_the_status_worker_sleeps_until_asked() {
    // a request wakes it at once; without one it waits its turn (resume.rs has the timing test)
    let t = std::thread::spawn(|| crate::resume::wait_or_refresh(5_000));
    std::thread::sleep(Duration::from_millis(50));
    crate::resume::request_refresh();
    assert!(t.join().unwrap());
}

/// BL9868 (PC5: about 1.6 `nmcli` a second at idle): the signals are those of PC5's NetworkManager and UPower.
#[test]
fn bl9868_the_neighbours_access_points_do_not_ask_for_a_reading() {
    use std::collections::HashMap;
    use zbus::zvariant::{ObjectPath, Value};
    const NM: &str = "/org/freedesktop/NetworkManager";
    const WIFI: &str = "org.freedesktop.NetworkManager.Device.Wireless";
    const AP: &str = "org.freedesktop.NetworkManager.AccessPoint";
    let matters = |m: zbus::Message| crate::dbus::host_signal_matters(&m);
    let signal = |path: &str, iface: &'static str, member: &'static str| zbus::Message::signal(path.to_string(), iface, member).unwrap();
    let changed = |of: &str, keys: &[&str]| {
        let map: HashMap<&str, Value> = keys.iter().map(|k| (*k, Value::from(1u32))).collect();
        signal("/org/freedesktop/NetworkManager/Devices/3", "org.freedesktop.DBus.Properties", "PropertiesChanged").build(&(of, map, Vec::<&str>::new())).unwrap()
    };
    let ap = ObjectPath::try_from(format!("{NM}/AccessPoint/16519")).unwrap();
    let active = ObjectPath::try_from(format!("{NM}/ActiveConnection/7")).unwrap();
    let objects = |path: &ObjectPath<'_>, of: &'static str| {
        let ifaces: HashMap<&str, HashMap<&str, Value>> = [(of, HashMap::new())].into();
        [signal("/org/freedesktop", "org.freedesktop.DBus.ObjectManager", "InterfacesAdded").build(&(path, ifaces)).unwrap(),
            signal("/org/freedesktop", "org.freedesktop.DBus.ObjectManager", "InterfacesRemoved").build(&(path, vec![of])).unwrap()]
    };
    // a scan
    for m in objects(&ap, AP) { assert!(!matters(m)); }
    for member in ["AccessPointAdded", "AccessPointRemoved"] {
        assert!(!matters(signal("/org/freedesktop/NetworkManager/Devices/3", WIFI, member).build(&(&ap,)).unwrap()));
    }
    assert!(!matters(changed(AP, &["LastSeen", "Strength"])));
    assert!(!matters(changed(WIFI, &["AccessPoints"])));
    assert!(!matters(changed(WIFI, &["LastScan"])));
    // the battery's voltage
    assert!(!matters(changed("org.freedesktop.UPower.Device", &["UpdateTime", "Voltage"])));
    // what the bar shows
    assert!(matters(changed(WIFI, &["AccessPoints", "ActiveAccessPoint"])), "another network");
    assert!(matters(changed("org.freedesktop.NetworkManager", &["WirelessEnabled"])), "the radio");
    assert!(matters(changed("org.freedesktop.NetworkManager", &["State"])));
    assert!(matters(changed("org.freedesktop.NetworkManager.Device.Wired", &["Carrier"])), "a cable");
    assert!(matters(changed("org.freedesktop.UPower.Device", &["UpdateTime", "Percentage"])));
    assert!(matters(changed("org.freedesktop.UPower", &["OnBattery"])));
    for m in objects(&active, "org.freedesktop.NetworkManager.Connection.Active") { assert!(matters(m)); }
    assert!(matters(signal(NM, "org.freedesktop.NetworkManager", "StateChanged").build(&(70u32,)).unwrap()));
}

/// BL9946: the compositor is told of each change of the volume or mute, and not of the volume the bar starts with.
#[test]
fn bl9946_the_compositor_hears_of_a_volume_change_once() {
    let mut seen = None;
    let mut read = |v, m| crate::dbus::level_message(&mut seen, (v, m));
    assert_eq!(read(45, false), None, "the volume at start");
    assert_eq!(read(45, false), None);
    assert_eq!(read(50, false).as_deref(), Some("level volume 50 on\n"));
    assert_eq!(read(50, false), None);
    assert_eq!(read(50, true).as_deref(), Some("level volume 50 muted\n"));
}
