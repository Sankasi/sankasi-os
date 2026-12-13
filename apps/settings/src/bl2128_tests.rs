//! BL2128: the Network pane against NetworkManager's D-Bus API as implemented by python-dbusmock (its `networkmanager` template, not the
//! real daemon) on a private system bus (`dbusmock_harness`). The pane's own zbus client reads the wired device, the pane lists it,
//! Configure edits the connection's IPv4 settings, and a refused or invalid write shows its reason in the pane and leaves the stored
//! settings as they were. The mock stores whatever it is sent, so a small wrapper template makes it refuse loopback and 0.0.0.0 the
//! way NetworkManager refuses an address it cannot use; that refusal is the test's own rule, named in the assertions.
use crate::dbusmock_harness::MockBus;
use crate::network::{self, wired};
use crate::panels::hits::{self, Act};
use std::time::{Duration, Instant};

const TEMPLATE: &str = r#"
import ipaddress
import dbus
from dbusmock.templates import networkmanager as nm
from dbusmock.templates.networkmanager import *  # noqa: F401,F403

_update = nm.ConnectionUpdate


def _refuse_unusable_addresses(settings):
    for entry in settings.get("ipv4", {}).get("address-data", []):
        ip = ipaddress.ip_address(str(entry["address"]))
        if ip.is_loopback or ip.is_unspecified:
            raise dbus.exceptions.DBusException(
                "ipv4.addresses: address '%s' is not usable" % ip,
                name="org.freedesktop.NetworkManager.Settings.InvalidProperty",
            )


def ConnectionUpdate(self, settings):
    _refuse_unusable_addresses(settings)
    return _update(self, settings)


nm.ConnectionUpdate = ConnectionUpdate
"#;

const SETUP: &str = r#"
NM = 'org.freedesktop.NetworkManager'
mock = dbus.Interface(bus.get_object(NM, '/org/freedesktop/NetworkManager'), 'org.freedesktop.DBus.Mock')
dev = mock.AddEthernetDevice('eth0', 'eth0', 100)
mock.SetProperty(dev, NM + '.Device.Wired', 'Speed', dbus.UInt32(1000))
mock.SetProperty(dev, NM + '.Device.Wired', 'Carrier', dbus.Boolean(True))
settings = dbus.Interface(bus.get_object(NM, '/org/freedesktop/NetworkManager/Settings'), NM + '.Settings')
conn = settings.AddConnection({
    'connection': {'id': 'Wired connection 1', 'type': '802-3-ethernet', 'uuid': '11111111-2222-3333-4444-555555555555'},
    'ipv4': {'method': 'auto'},
})
mock.AddActiveConnection([dev], conn, '/', 'eth0act', 2)
ip4 = '/org/freedesktop/NetworkManager/IP4Config/1'
mock.AddObject(ip4, NM + '.IP4Config', {
    'AddressData': dbus.Array([dbus.Dictionary({'address': '10.10.77.10', 'prefix': dbus.UInt32(24)}, signature='sv')], signature='a{sv}'),
}, [])
dev_mock = dbus.Interface(bus.get_object(NM, dev), 'org.freedesktop.DBus.Mock')
dev_mock.AddProperty(NM + '.Device', 'Ip4Config', dbus.ObjectPath(ip4))
print(conn)
"#;

/// The stored IPv4 settings of the connection, read straight from the mock: method, address, prefix, gateway.
fn stored(bus: &MockBus, conn: &str) -> String {
    bus.python(&format!(
        "c = dbus.Interface(bus.get_object('org.freedesktop.NetworkManager', '{conn}'), 'org.freedesktop.NetworkManager.Settings.Connection')\n\
         ip = c.GetSettings().get('ipv4', {{}})\n\
         ad = ip.get('address-data', [])\n\
         print(str(ip.get('method', '')), ','.join('%s/%d' % (str(a['address']), int(a['prefix'])) for a in ad), str(ip.get('gateway', '')))"
    ))
}

fn wait_snapshot(test: impl Fn(&network::Snapshot) -> bool) -> network::Snapshot {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        network::poll(true);
        let s = network::pane_snapshot();
        if test(&s) {
            return s;
        }
        assert!(Instant::now() < until, "the network snapshot never matched; last: {:?}", s.status);
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn type_into(field: wired::Field, text: &str) {
    wired::begin_edit(field);
    while wired::view().1.map(|(_, t)| !t.is_empty()).unwrap_or(false) {
        assert!(wired::key(14));
    }
    for c in text.chars() {
        assert!(wired::typing(c));
    }
    wired::key(28);
}

#[test]
fn bl2128_network_pane_lists_the_wired_connection_applies_a_static_address_and_shows_refusals() {
    let mut bus = MockBus::start();
    let template = bus.dir().join("sk_networkmanager.py");
    std::fs::write(&template, TEMPLATE).unwrap();
    bus.mock(template.to_str().unwrap(), "org.freedesktop.NetworkManager");
    let conn = bus.python(SETUP);
    network::use_test_bus(Some(bus.address()));
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            wired::close();
            network::use_test_bus(None);
        }
    }
    let _reset = Reset;

    // the pane lists the device NetworkManager reports: interface, address and the link speed it carries
    let snap = wait_snapshot(|s| s.status.wired_connected && s.status.wired_ip.is_some() && !s.pending);
    assert_eq!(snap.status.wired_interface.as_deref(), Some("eth0"));
    assert_eq!(snap.status.wired_ip.as_deref(), Some("10.10.77.10"));
    assert_eq!(snap.status.wired_speed, Some(1000));
    let mut pane = crate::pane_clicks::open("Network");
    assert!(hits::centre_of(&Act::WiredConfigure).is_some(), "a connected wired device offers Configure");

    // Configure opens on the stored settings (Automatic)
    assert!(crate::pane_clicks::click(&mut pane, &Act::WiredConfigure));
    assert!(wired::is_open());
    assert!(!wired::view().0.manual);
    assert_eq!(stored(&bus, &conn), "auto");

    // Manual, address, prefix and gateway: each commit is written to NetworkManager; the last one completes the static address
    crate::pane_clicks::redraw(&pane);
    assert!(crate::pane_clicks::click(&mut pane, &Act::WiredMethod));
    type_into(wired::Field::Address, "10.10.77.50");
    type_into(wired::Field::Prefix, "24");
    type_into(wired::Field::Gateway, "10.10.77.1");
    assert_eq!(wired::view().2, None, "a good configuration shows no error");
    assert_eq!(stored(&bus, &conn), "manual 10.10.77.50/24 10.10.77.1", "the static address is read back from NetworkManager");

    // an address that is not an address: refused before it is sent, the reason in the pane, the stored settings unchanged
    type_into(wired::Field::Address, "10.10.0");
    crate::pane_clicks::redraw(&pane);
    let shown = crate::panels::WIRED_TEXT.with(|t| t.borrow().clone()).expect("the failure line is drawn in the wired section");
    assert!(shown.contains("IPv4 address"), "{shown}");
    assert_eq!(wired::view().0.address, "10.10.77.50", "the field reverts");
    assert_eq!(stored(&bus, &conn), "manual 10.10.77.50/24 10.10.77.1");

    // an address NetworkManager itself refuses: sent, refused by the service, its message shown, stored settings unchanged
    type_into(wired::Field::Address, "127.0.0.1");
    crate::pane_clicks::redraw(&pane);
    let shown = crate::panels::WIRED_TEXT.with(|t| t.borrow().clone()).expect("the failure line is drawn");
    assert!(shown.contains("NetworkManager refused the change") && shown.contains("not usable"), "{shown}");
    assert_eq!(wired::view().0.address, "10.10.77.50");
    assert_eq!(stored(&bus, &conn), "manual 10.10.77.50/24 10.10.77.1");
}

/// BL2147: in a live frame of the Network pane the wired "Configure" link is drawn in the text_action token (not the accent or the link
/// colour) and measures at least 4.5:1 against the pane, in both looks; found by the geometry the pane registered for its action.
#[test]
fn bl2147_the_network_pane_configure_action_uses_text_action_at_4_5_to_1() {
    let mut bus = MockBus::start();
    let template = bus.dir().join("sk_networkmanager.py");
    std::fs::write(&template, TEMPLATE).unwrap();
    bus.mock(template.to_str().unwrap(), "org.freedesktop.NetworkManager");
    let _conn = bus.python(SETUP);
    network::use_test_bus(Some(bus.address()));
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            wired::close();
            network::use_test_bus(None);
        }
    }
    let _reset = Reset;
    let _snap = wait_snapshot(|s| s.status.wired_connected && s.status.wired_ip.is_some() && !s.pending);
    let state = crate::pane_clicks::open("Network");
    for name in ["dark", "light"] {
        let mut theme = sankasi_ui::theme::Theme::named(name);
        // BL4045: Configure is drawn over the status card, which cross-fades when its content changes (here: the dark look to the light one); Reduce Motion shows
        // the card whole, so the measurement is of the card and not of its fade
        theme.reduce_motion = true;
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut buf = sankasi_toolkit::render::Renderer::new(1280, 1600);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 1280 - 240 - 64);
        let hit = hits::all().into_iter().find(|h| h.act == Act::WiredConfigure).expect("a connected wired device offers Configure");
        // the label is drawn at the right of the hit target (its padding is part of the target): sample the target's rectangle
        let (pw, _) = buf.size_px();
        let mut counts: std::collections::HashMap<[u8; 3], usize> = Default::default();
        let mut px = vec![];
        for y in hit.y..hit.y + hit.h {
            for x in hit.x..hit.x + hit.w {
                let c = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * pw + x as u32) as usize]);
                *counts.entry(c).or_default() += 1;
                px.push(c);
            }
        }
        let bg = *counts.iter().max_by_key(|(_, n)| **n).unwrap().0;
        let ink = px.into_iter().max_by_key(|c| (0..3).map(|i| (c[i] as i32 - bg[i] as i32).abs()).sum::<i32>()).unwrap();
        // BL9005 (BL5419, later than BL2147/BL4045): Configure is a glass capsule (accent at 0.85 over the surface) and its label is accent_fg:
        // the full-coverage text pixels are exactly that ink, and it is neither the plain accent nor the link role
        assert_eq!(ink, theme.token("accent_fg").unwrap_or([255, 255, 255]), "{name}: the label is the accent foreground on the capsule");
        assert_ne!(ink, theme.token("accent").unwrap(), "{name}: not the accent");
        assert_ne!(ink, theme.text_link(), "{name}: not the link role");
        let _ = &theme;
        let ratio = sankasi_ui::theme::contrast(ink, bg);
        // BL9034: the 4.5:1 rule stands on the painted pair
        assert!(ratio >= 4.5, "{name}: Configure ink {ink:?} measures {ratio:.2}:1 against the capsule {bg:?}, below 4.5:1");
    }
}
