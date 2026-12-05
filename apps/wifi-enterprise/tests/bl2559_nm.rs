//! BL2559: the connection against a NetworkManager of our own on a private system bus: PEAP with a wrong password ends in the refusal the
//! dialog shows inline (and the profile is removed again); the right password connects within three seconds.
use sankasi_network::eap::{EapConfig, EapMethod};
use sankasi_wifi_enterprise::nm::{self, ConnectError};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{connection::Builder, interface, Connection, SignalContext};

const RIGHT: &str = "correct horse";

#[derive(Default, Clone)]
struct Seen {
    settings: Arc<Mutex<Vec<HashMap<String, HashMap<String, OwnedValue>>>>>,
    deleted: Arc<Mutex<u32>>,
}

struct Root(Seen);
#[interface(name = "org.freedesktop.NetworkManager")]
impl Root {
    fn get_devices(&self) -> Vec<OwnedObjectPath> {
        vec![OwnedObjectPath::try_from("/org/freedesktop/NetworkManager/Devices/1").unwrap()]
    }
    async fn add_and_activate_connection(
        &self,
        settings: HashMap<String, HashMap<String, OwnedValue>>,
        device: OwnedObjectPath,
        _ap: OwnedObjectPath,
        #[zbus(connection)] conn: &Connection,
    ) -> (OwnedObjectPath, OwnedObjectPath) {
        let password = settings["802-1x"].get("password").and_then(|v| String::try_from(v.try_clone().unwrap()).ok()).unwrap_or_default();
        self.0.settings.lock().unwrap().push(settings);
        let ctxt = SignalContext::new(conn, device.as_str()).unwrap();
        // CONFIG, then NEED_AUTH with NO_SECRETS (the refusal), or IP_CONFIG, then ACTIVATED
        let steps: &[(u32, u32, u32)] = if password == RIGHT { &[(50, 40, 0), (70, 50, 0), (100, 70, 0)] } else { &[(50, 40, 0), (60, 50, 7)] };
        for (new, old, reason) in steps {
            Device::state_changed(&ctxt, *new, *old, *reason).await.unwrap();
        }
        (OwnedObjectPath::try_from("/org/freedesktop/NetworkManager/Settings/1").unwrap(), OwnedObjectPath::try_from("/org/freedesktop/NetworkManager/ActiveConnection/1").unwrap())
    }
}
struct Device;
#[interface(name = "org.freedesktop.NetworkManager.Device")]
impl Device {
    #[zbus(property)]
    fn device_type(&self) -> u32 {
        2
    }
    #[zbus(signal)]
    async fn state_changed(ctxt: &SignalContext<'_>, new: u32, old: u32, reason: u32) -> zbus::Result<()>;
}
struct Wireless;
#[interface(name = "org.freedesktop.NetworkManager.Device.Wireless")]
impl Wireless {
    #[zbus(property)]
    fn access_points(&self) -> Vec<OwnedObjectPath> {
        vec![OwnedObjectPath::try_from("/org/freedesktop/NetworkManager/AccessPoint/1").unwrap()]
    }
}
struct Ap;
#[interface(name = "org.freedesktop.NetworkManager.AccessPoint")]
impl Ap {
    #[zbus(property)]
    fn ssid(&self) -> Vec<u8> {
        b"Corp".to_vec()
    }
}
struct Profile(Seen);
#[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl Profile {
    fn delete(&self) {
        *self.0.deleted.lock().unwrap() += 1;
    }
}

struct Bus(Child);
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn config(password: &str) -> EapConfig {
    let mut c = EapConfig::new(EapMethod::Peap);
    c.identity = "alice@corp.example".into();
    c.password = password.into();
    c
}

#[tokio::test(flavor = "multi_thread")]
async fn bl2559_peap_with_a_wrong_password_is_refused_inline_and_the_right_one_connects_within_3_seconds() {
    let mut bus = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("dbus-daemon");
    let mut address = String::new();
    BufReader::new(bus.stdout.take().unwrap()).read_line(&mut address).unwrap();
    let _bus = Bus(bus);
    let address = address.trim().to_string();
    let seen = Seen::default();
    let _nm = Builder::address(address.as_str())
        .unwrap()
        .name("org.freedesktop.NetworkManager")
        .unwrap()
        .serve_at("/org/freedesktop/NetworkManager", Root(seen.clone()))
        .unwrap()
        .serve_at("/org/freedesktop/NetworkManager/Devices/1", Device)
        .unwrap()
        .serve_at("/org/freedesktop/NetworkManager/Devices/1", Wireless)
        .unwrap()
        .serve_at("/org/freedesktop/NetworkManager/AccessPoint/1", Ap)
        .unwrap()
        .serve_at("/org/freedesktop/NetworkManager/Settings/1", Profile(seen.clone()))
        .unwrap()
        .build()
        .await
        .unwrap();
    let client = Builder::address(address.as_str()).unwrap().build().await.unwrap();
    // wrong password: the credentials' refusal, in the words of the dialog; the profile is removed so the next attempt starts clean
    let wrong = nm::connect_async(&client, &config("not it"), "Corp").await;
    assert_eq!(wrong, Err(ConnectError::Refused("Authentication failed: invalid credentials")));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(*seen.deleted.lock().unwrap(), 1, "the failed profile is deleted");
    // the right one, in the same dialog: connected within 3 s
    let start = Instant::now();
    let ok = nm::connect_async(&client, &config(RIGHT), "Corp").await;
    assert_eq!(ok, Ok(()));
    assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());
    // what NetworkManager was given: WPA-Enterprise, PEAP, MSCHAPv2, the identity and the password
    let all = seen.settings.lock().unwrap();
    assert_eq!(all.len(), 2);
    let s = &all[1];
    assert_eq!(String::try_from(s["802-11-wireless-security"]["key-mgmt"].try_clone().unwrap()).unwrap(), "wpa-eap");
    assert_eq!(String::try_from(s["802-1x"]["identity"].try_clone().unwrap()).unwrap(), "alice@corp.example");
    assert_eq!(String::try_from(s["802-1x"]["phase2-auth"].try_clone().unwrap()).unwrap(), "mschapv2");
    assert_eq!(Vec::<String>::try_from(s["802-1x"]["eap"].try_clone().unwrap()).unwrap(), vec!["peap".to_string()]);
    assert!(s.contains_key("ipv4"));
    drop(all);
    // a network that is not in range is an error of its own, not a refusal
    let gone = nm::connect_async(&client, &config(RIGHT), "Elsewhere").await;
    assert!(matches!(gone, Err(ConnectError::Other(_))), "{gone:?}");
}
