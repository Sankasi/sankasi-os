//! BL4408 (owner on the test laptop, 4 Dec: "why wifi connection is not available in login screen"): the login screen's top-right status is a Wi-Fi
//! menu (design, design-review/greeter-wifi-0700/spec.md): it lists the networks, joins one with its password, shows the connected state,
//! and says when there is nothing to show. What it adds is a system connection (no per-user permissions, its secret stored with it), and
//! the greeter package ships the narrow polkit rule that lets _greetd add and activate one.

use crate::wifi_menu::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::sync::{Arc, Mutex};

/// A NetworkManager that answers what the test says.
struct Fake {
    radio: Radio,
    nets: Vec<Network>,
    /// the password that works
    psk: &'static str,
    joined: Mutex<Vec<(String, Option<String>)>>,
}

impl Backend for Fake {
    fn scan(&self) -> Result<(Radio, Vec<Network>), String> {
        Ok((self.radio, self.nets.clone()))
    }
    fn join(&self, ssid: &str, psk: Option<&str>) -> Result<(), JoinError> {
        self.joined.lock().unwrap().push((ssid.to_string(), psk.map(str::to_string)));
        match psk {
            Some(p) if p != self.psk => Err(JoinError::WrongPassword),
            _ => Ok(()),
        }
    }
    fn set_radio(&self, _on: bool) -> Result<(), String> {
        Ok(())
    }
}

fn net(ssid: &str, signal: u8, secured: bool, in_use: bool) -> Network {
    Network { ssid: ssid.into(), signal, secured, in_use }
}

fn fake(radio: Radio, nets: Vec<Network>) -> Arc<Fake> {
    Arc::new(Fake { radio, nets, psk: "correct horse", joined: Mutex::new(Vec::new()) })
}

/// Wait for the background job the menu started.
fn settle(m: &mut WifiMenu) {
    for _ in 0..200 {
        if m.poll() && !m.busy() {
            return;
        }
        if !m.busy() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the background job never answered");
}

const W: i32 = 1920;

fn draw(m: &WifiMenu) -> Renderer {
    let mut buf = Renderer::new(W as u32, 1080);
    let (mut h, mut b, mut c) = (FontCache::new(13.0), FontCache::new(13.0), FontCache::new(12.0));
    m.draw(&mut buf, &Theme::dark(), W, &mut h, &mut b, &mut c, "", [220, 220, 220]);
    buf
}

fn centre(r: (i32, i32, u32, u32)) -> (i32, i32) {
    (r.0 + r.2 as i32 / 2, r.1 + r.3 as i32 / 2)
}

/// Where a part of the open menu is (searching the panel for it).
fn find(m: &WifiMenu, want: Hit) -> (i32, i32) {
    for y in (60..900).step_by(2) {
        for x in (W - 360..W).step_by(2) {
            if m.hit(x, y) == Some(want) {
                return (x + 4, y + 4);
            }
        }
    }
    panic!("{want:?} is not in the menu");
}

#[test]
fn bl4408_scan_output_is_parsed_and_ordered_connected_first_then_strongest() {
    let out = "*:Home:70:WPA2\n :Cafe\\:Guest:90:--\n :Home:40:WPA2\n :Neighbour:55:WPA1 WPA2\n ::30:WPA2\n";
    let nets = order(parse_scan(out));
    let names: Vec<&str> = nets.iter().map(|n| n.ssid.as_str()).collect();
    assert_eq!(names, ["Home", "Cafe:Guest", "Neighbour"], "one row per name, the connected one first, hidden networks left out");
    assert!(nets[0].in_use && nets[0].secured && nets[0].signal == 70);
    assert!(!nets[1].secured, "-- is an open network");
}

#[test]
fn bl4408_a_joined_network_is_a_system_connection_with_no_per_user_permissions() {
    let s = system_connection("Home", Some("correct horse"), "0b5f3e3a-1111-4222-8333-444455556666");
    let get = |sec: &str, key: &str| s.iter().find(|(a, b, _)| *a == sec && *b == key).map(|(_, _, v)| v.clone());
    assert_eq!(get("connection", "permissions"), Some(Setting::StrList(Vec::new())), "no per-user permissions: every account and the login screen");
    assert_eq!(get("connection", "autoconnect"), Some(Setting::Bool(true)), "it comes up at boot by itself");
    assert_eq!(get("802-11-wireless-security", "psk-flags"), Some(Setting::U32(0)), "the secret is stored with the connection, not in a keyring");
    assert_eq!(get("802-11-wireless-security", "key-mgmt"), Some(Setting::Str("wpa-psk".into())));
    assert_eq!(get("802-11-wireless", "ssid"), Some(Setting::Bytes(b"Home".to_vec())));
    assert!(!format!("{s:?}").contains("user:"), "no user: permission entry anywhere");
    let open = system_connection("Cafe", None, "0b5f3e3a-1111-4222-8333-444455556666");
    assert!(open.iter().all(|(sec, _, _)| *sec != "802-11-wireless-security"), "an open network has no security section");
}

#[test]
fn bl4408_the_menu_lists_joins_with_a_password_and_shows_the_connected_state() {
    let b = fake(Radio::On, vec![net("Home", 80, true, false), net("Cafe", 60, false, false)]);
    let mut m = WifiMenu::new(b.clone());
    m.start_scan();
    settle(&mut m);
    assert_eq!(m.label("Wired"), "Not Connected");
    draw(&m);
    // the trigger opens the menu and looks again
    let t = centre(m.trigger_rect());
    assert_eq!(m.click(t.0, t.1), Some(true));
    assert!(m.open && m.scanning, "Scanning\u{2026} while it looks");
    settle(&mut m);
    let before = draw(&m);
    let r0 = find(&m, Hit::Row(0));
    let _ = find(&m, Hit::Row(1));
    assert!(before.pixels().iter().any(|&p| p != 0), "the panel is drawn");
    // a secured network asks for its password; a wrong one says so and keeps the field; Retry with the right one joins
    m.click(r0.0, r0.1);
    assert!(matches!(m.join.as_ref().map(|j| &j.phase), Some(JoinPhase::Editing)), "the password field opens for a secured network");
    draw(&m);
    let _ = find(&m, Hit::Field);
    m.text("wrong");
    m.key(28);
    assert!(matches!(m.join.as_ref().map(|j| &j.phase), Some(JoinPhase::Connecting)), "Enter joins: connecting");
    settle(&mut m);
    assert_eq!(m.join.as_ref().map(|j| j.phase.clone()), Some(JoinPhase::Failed(JoinError::WrongPassword)), "Incorrect password");
    assert_eq!(m.join.as_ref().unwrap().password, "wrong", "the password stays editable");
    for _ in 0..5 {
        m.key(14);
    }
    m.text("correct horse");
    draw(&m);
    let join = find(&m, Hit::Join);
    m.click(join.0, join.1);
    settle(&mut m);
    assert!(m.join.is_none(), "joined: the joining area closes");
    assert_eq!(m.connected(), Some("Home"));
    assert_eq!(m.label(""), "Home", "the trigger shows the network at once");
    assert_eq!(m.networks[0].ssid, "Home", "the connected network is on top");
    assert_eq!(b.joined.lock().unwrap().last().cloned(), Some(("Home".into(), Some("correct horse".into()))));
    // an open network joins at once, with no password
    draw(&m);
    let r1 = find(&m, Hit::Row(1));
    m.click(r1.0, r1.1);
    settle(&mut m);
    assert_eq!(m.connected(), Some("Cafe"));
    assert_eq!(b.joined.lock().unwrap().last().cloned(), Some(("Cafe".into(), None)));
    // Escape closes, and so does a click outside
    m.key(1);
    assert!(!m.open);
    draw(&m);
    let t = centre(m.trigger_rect());
    m.click(t.0, t.1);
    settle(&mut m);
    draw(&m);
    assert_eq!(m.click(100, 900), Some(true), "a click outside is the menu's: it closes");
    assert!(!m.open);
}

#[test]
fn bl4408_no_adapter_radio_off_and_no_networks_say_so() {
    for (radio, nets, label) in [(Radio::NoAdapter, vec![], "No Wi-Fi Adapter"), (Radio::Off, vec![], "Wi-Fi Off"), (Radio::On, vec![], "Not Connected")] {
        let mut m = WifiMenu::new(fake(radio, nets));
        m.start_scan();
        settle(&mut m);
        assert_eq!(m.label("Wired"), label);
        draw(&m);
        let t = centre(m.trigger_rect());
        m.click(t.0, t.1);
        settle(&mut m);
        draw(&m);
        assert!((0..MAX_ROWS).all(|i| (W - 360..W).all(|x| (60..400).all(|y| m.hit(x, y) != Some(Hit::Row(i))))), "{label}: no rows");
        if radio == Radio::On {
            let _ = find(&m, Hit::Rescan);
        }
    }
    // before NetworkManager answers, the sysfs status is the label (and the trigger)
    let m = WifiMenu::new(fake(Radio::On, vec![]));
    assert_eq!(m.label("Wired"), "Wired");
}

#[test]
fn bl4408_the_greeter_package_ships_a_narrow_polkit_rule_for_greetd() {
    let rule = include_str!("../../../image/polkit/rules.d/49-sankasi-greeter-wifi.rules");
    let code: String = rule.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    assert!(code.contains("subject.user == \"_greetd\"") && code.contains("subject.local"), "only the login screen's user, on the local seat");
    let actions: Vec<&str> = code.match_indices("org.freedesktop.").map(|(i, _)| code[i..].split('"').next().unwrap()).collect();
    assert_eq!(actions, [
        "org.freedesktop.NetworkManager.wifi.scan",
        "org.freedesktop.NetworkManager.enable-disable-wifi",
        "org.freedesktop.NetworkManager.settings.modify.system",
        "org.freedesktop.NetworkManager.network-control",
    ], "only these actions");
    assert!(!code.contains("indexOf(\"org.freedesktop.NetworkManager.\")") && !code.contains("startsWith"), "no wildcard over NetworkManager");
    let build = include_str!("../../../image/build-deb.sh");
    let greeter = &build[build.find("/tmp/sankasi-greeter.").expect("the greeter package")..];
    let greeter = &greeter[..greeter.find("build_deb \"sankasi-greeter\"").expect("its build")];
    assert!(greeter.contains("polkit/rules.d/49-sankasi-greeter-wifi.rules\" \"$STG/usr/share/polkit-1/rules.d/49-sankasi-greeter-wifi.rules\""), "sankasi-greeter installs the rule");
}

/// BL4408: joining a network the machine already knows reuses its profile (the password is updated) instead of adding a second one.
#[test]
fn bl4408_a_known_network_reuses_its_profile() {
    let out = "0b5f3e3a-1111-4222-8333-444455556666:802-11-wireless:Home\nfeedface-1111-4222-8333-444455556666:802-3-ethernet:Wired connection 1\n12345678-1111-4222-8333-444455556666:802-11-wireless:Cafe\\:Guest\n";
    let wifi = parse_profiles(out);
    assert_eq!(wifi, vec![("0b5f3e3a-1111-4222-8333-444455556666".to_string(), "Home".to_string()), ("12345678-1111-4222-8333-444455556666".to_string(), "Cafe:Guest".to_string())], "only the Wi-Fi profiles");
    let saved = vec![
        SavedProfile { uuid: "a".into(), name: "Sankasi installer Home".into(), ssid: "Home".into() },
        SavedProfile { uuid: "b".into(), name: "Home".into(), ssid: "Home".into() },
        SavedProfile { uuid: "c".into(), name: "Cafe".into(), ssid: "Cafe".into() },
    ];
    assert_eq!(find_profile(&saved, "Home").map(|p| p.uuid.as_str()), Some("b"), "the one named after the network first");
    assert_eq!(find_profile(&saved[..1], "Home").map(|p| p.uuid.as_str()), Some("a"), "else any profile for that network (the installer's)");
    assert_eq!(find_profile(&saved, "Office"), None, "a new network gets a new profile");
    let src = include_str!("wifi_menu.rs");
    let join = &src[src.find("fn join(&self, ssid: &str, psk: Option<&str>) -> Result<(), JoinError> {").unwrap()..];
    let join = &join[..join.find("fn set_radio").unwrap()];
    assert!(join.contains("find_profile(") && join.contains("\"Update\"") && join.contains("GetConnectionByUuid"), "a known network is updated in place");
    assert!(join.contains("if !created"), "a failed join removes only a profile it added");
}
