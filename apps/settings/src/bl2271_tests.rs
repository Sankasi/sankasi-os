//! BL2271 (dbusmock): the Bluetooth pane against BlueZ's D-Bus API. python-dbusmock serves org.bluez (its bluez5 template) on the
//! private system bus of dbusmock_harness; the pane's own client talks to it. With no adapter the pane says so; an adapter appearing is
//! noticed; the power switch changes the adapter's Powered property; a scan starts discovery; a device row pairs and then connects with
//! the state shown in the row; and removing the adapter shows the no-adapter message within 2 s.
use crate::dbusmock_harness::MockBus;
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::Act;
use std::time::{Duration, Instant};

const MOCK: &str = "mock = dbus.Interface(bus.get_object('org.bluez', '/'), 'org.bluez.Mock')\n";
const ADDR: &str = "11:22:33:44:55:66";

fn prop(bus: &MockBus, path: &str, iface: &str, name: &str) -> String {
    bus.python(&format!("p = dbus.Interface(bus.get_object('org.bluez', '{path}'), 'org.freedesktop.DBus.Properties')\nprint(bool(p.Get('{iface}', '{name}')))"))
}

fn until(what: &str, within: Duration, mut ok: impl FnMut() -> bool) -> Duration {
    let t0 = Instant::now();
    while !ok() {
        assert!(t0.elapsed() < within, "{what}: not within {within:?}");
        std::thread::sleep(Duration::from_millis(40));
    }
    t0.elapsed()
}

#[test]
fn bl2271_dbusmock_bluez_adapter_power_scan_pair_connect_and_the_adapter_going_away() {
    if !crate::dbusmock_harness::venv().join("bin/python").exists() {
        eprintln!("bl2271: the dbusmock venv is missing, skipped");
        return;
    }
    let mut bus = MockBus::start();
    bus.mock("bluez5", "org.bluez");
    crate::bluetooth::use_bus(Some(bus.address()));
    let mut s = open("Bluetooth");
    let settle = |s: &crate::state::SettingsState| {
        crate::bluetooth::poll(true);
        redraw(s);
    };

    // no adapter: the pane says so, and nothing is offered
    until("no adapter is reported", Duration::from_secs(10), || {
        settle(&s);
        crate::bluetooth::live_snapshot().failure.is_none() && !crate::bluetooth::adapter_present() && crate::panels::hits::all().iter().all(|h| matches!(h.act, Act::LearnMore(_))) // (the pane's Learn more link, BL2698, is not a control)
    });

    // an adapter appears
    bus.python(&format!("{MOCK}mock.AddAdapter('hci0', 'my-computer')"));
    until("the adapter is noticed", Duration::from_secs(5), || {
        settle(&s);
        crate::bluetooth::adapter_present()
    });
    let adapter = "/org/bluez/hci0";
    assert_eq!(prop(&bus, adapter, "org.bluez.Adapter1", "Powered"), "True");

    // the power switch changes the adapter's property, both ways
    assert!(click(&mut s, &Act::BluetoothPower));
    until("power off", Duration::from_secs(5), || {
        settle(&s);
        prop(&bus, adapter, "org.bluez.Adapter1", "Powered") == "False" && !crate::bluetooth::is_enabled()
    });
    assert!(click(&mut s, &Act::BluetoothPower));
    until("power on", Duration::from_secs(5), || {
        settle(&s);
        prop(&bus, adapter, "org.bluez.Adapter1", "Powered") == "True" && crate::bluetooth::is_enabled()
    });

    // a scan starts discovery; the device BlueZ knows about is listed
    bus.python(&format!("{MOCK}mock.AddDevice('hci0', '{ADDR}', 'Fixture Headset')"));
    redraw(&s);
    assert!(click(&mut s, &Act::BluetoothScan), "the pane offers a scan while powered");
    until("discovery on", Duration::from_secs(5), || {
        settle(&s);
        prop(&bus, adapter, "org.bluez.Adapter1", "Discovering") == "True"
    });
    until("the device is listed", Duration::from_secs(5), || {
        settle(&s);
        crate::bluetooth::devices().iter().any(|d| d.address == ADDR && d.name == "Fixture Headset")
    });
    let dev = format!("/org/bluez/hci0/dev_{}", ADDR.replace(':', "_"));
    assert_eq!(prop(&bus, &dev, "org.bluez.Device1", "Paired"), "False");

    // pair: the row's first press
    let row = Act::BluetoothDevice(ADDR.into());
    assert!(click(&mut s, &row));
    until("paired", Duration::from_secs(5), || {
        settle(&s);
        prop(&bus, &dev, "org.bluez.Device1", "Paired") == "True" && crate::bluetooth::devices().iter().any(|d| d.address == ADDR && d.paired)
    });
    // connect: the second press. (dbusmock keeps a device's Connected apart from its properties, so what proves the connection is that
    // asking again is answered by BlueZ's own "Already Connected", which the row then shows.)
    assert!(click(&mut s, &row));
    until("the connect request finished", Duration::from_secs(5), || {
        settle(&s);
        crate::bluetooth::live_snapshot().busy.is_none() && crate::bluetooth::live_snapshot().failure.is_none()
    });
    std::thread::sleep(Duration::from_millis(600));
    settle(&s);
    assert!(click(&mut s, &row));
    until("BlueZ says it is connected already", Duration::from_secs(5), || {
        settle(&s);
        crate::bluetooth::live_snapshot().failure.as_deref().is_some_and(|f| f.contains("Already Connected"))
    });

    // the adapter is removed: the no-adapter state within 2 s
    bus.python(&format!("{MOCK}mock.RemoveAdapterWithDevices('hci0')"));
    let took = until("no adapter after removal", Duration::from_secs(2), || {
        settle(&s);
        !crate::bluetooth::adapter_present()
    });
    assert!(took <= Duration::from_secs(2), "{took:?}");
    assert!(crate::panels::hits::all().iter().all(|h| matches!(h.act, Act::LearnMore(_))), "the pane offers nothing without an adapter (but its Learn more link, BL2698)");
    crate::bluetooth::use_bus(None);
}
