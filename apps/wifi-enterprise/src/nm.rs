//! The connection with NetworkManager: AddAndActivateConnection with the 802-1x settings of `EapConfig`, then the device's state until it
//! is activated or fails; a failure that is the credentials' becomes the dialog's inline message.
use futures_util::StreamExt;
use sankasi_network::eap::{self, EapConfig, SettingValue};
use std::collections::HashMap;
use std::time::Duration;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, Proxy};

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
/// NM_DEVICE_STATE_NEED_AUTH, ACTIVATED, FAILED.
const NEED_AUTH: u32 = 60;
const ACTIVATED: u32 = 100;
const FAILED: u32 = 120;
pub const TIMEOUT: Duration = Duration::from_secs(25);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectError {
    /// The credentials were refused: the message under the password field.
    Refused(&'static str),
    /// Anything else (no Wi-Fi device, the network is out of range, a timeout...).
    Other(String),
}

fn value(v: &SettingValue) -> OwnedValue {
    let v: Value = match v {
        SettingValue::Str(s) => Value::from(s.clone()),
        SettingValue::StrList(l) => Value::from(l.clone()),
        SettingValue::Bytes(b) => Value::from(b.clone()),
    };
    OwnedValue::try_from(v).expect("a plain value")
}

/// The settings dictionary NetworkManager wants: the 802-1x ones, plus automatic IP and a fresh uuid.
pub fn settings(cfg: &EapConfig, ssid: &str, uuid: &str) -> HashMap<String, HashMap<String, OwnedValue>> {
    let mut out: HashMap<String, HashMap<String, OwnedValue>> = cfg
        .nm_settings(ssid)
        .into_iter()
        .map(|(group, entries)| (group.to_string(), entries.iter().map(|(k, v)| (k.to_string(), value(v))).collect()))
        .collect();
    out.get_mut("connection").unwrap().insert("uuid".into(), OwnedValue::try_from(Value::from(uuid.to_string())).unwrap());
    for g in ["ipv4", "ipv6"] {
        out.insert(g.into(), HashMap::from([("method".to_string(), OwnedValue::try_from(Value::from("auto")).unwrap())]));
    }
    out
}

async fn wifi_device_and_ap(conn: &Connection, ssid: &str) -> zbus::Result<(OwnedObjectPath, OwnedObjectPath)> {
    let nm = Proxy::new(conn, NM, NM_PATH, NM).await?;
    let devices: Vec<OwnedObjectPath> = nm.call("GetDevices", &()).await?;
    for d in devices {
        let dev = Proxy::new(conn, NM, d.as_str(), "org.freedesktop.NetworkManager.Device").await?;
        if dev.get_property::<u32>("DeviceType").await? != 2 {
            continue;
        }
        let wireless = Proxy::new(conn, NM, d.as_str(), "org.freedesktop.NetworkManager.Device.Wireless").await?;
        let aps: Vec<OwnedObjectPath> = wireless.get_property("AccessPoints").await?;
        for ap in aps {
            let p = Proxy::new(conn, NM, ap.as_str(), "org.freedesktop.NetworkManager.AccessPoint").await?;
            let name: Vec<u8> = p.get_property("Ssid").await?;
            if name == ssid.as_bytes() {
                return Ok((d, ap));
            }
        }
    }
    Err(zbus::Error::Failure(format!("{ssid} is not in range")))
}

/// Connect, wait for the result, and (on a failure) remove the profile again so that the next attempt starts clean.
pub async fn connect_async(conn: &Connection, cfg: &EapConfig, ssid: &str) -> Result<(), ConnectError> {
    let other = |e: zbus::Error| ConnectError::Other(e.to_string());
    let (device, ap) = wifi_device_and_ap(conn, ssid).await.map_err(other)?;
    let dev = Proxy::new(conn, NM, device.as_str(), "org.freedesktop.NetworkManager.Device").await.map_err(other)?;
    // listen before asking: the first state change may come before the answer
    let mut changes = dev.receive_signal("StateChanged").await.map_err(other)?;
    let uuid = std::fs::read_to_string("/proc/sys/kernel/random/uuid").unwrap_or_else(|_| "00000000-0000-4000-8000-000000000000".into());
    let nm = Proxy::new(conn, NM, NM_PATH, NM).await.map_err(other)?;
    let (profile, _active): (OwnedObjectPath, OwnedObjectPath) = nm
        .call("AddAndActivateConnection", &(settings(cfg, ssid, uuid.trim()), ObjectPath::try_from(device.as_str()).unwrap(), ObjectPath::try_from(ap.as_str()).unwrap()))
        .await
        .map_err(other)?;
    let result = tokio::time::timeout(TIMEOUT, async {
        while let Some(m) = changes.next().await {
            let Ok((new, _old, reason)) = m.body().deserialize::<(u32, u32, u32)>() else { continue };
            match new {
                ACTIVATED => return Ok(()),
                NEED_AUTH | FAILED => {
                    return Err(match eap::failure_message(reason) {
                        Some(message) => ConnectError::Refused(message),
                        None => ConnectError::Other(format!("the connection failed (reason {reason})")),
                    })
                }
                _ => {}
            }
        }
        Err(ConnectError::Other("NetworkManager went away".into()))
    })
    .await
    .unwrap_or_else(|_| Err(ConnectError::Other("the connection timed out".into())));
    if result.is_err() {
        if let Ok(p) = Proxy::new(conn, NM, profile.as_str(), "org.freedesktop.NetworkManager.Settings.Connection").await {
            let _: zbus::Result<()> = p.call("Delete", &()).await;
        }
    }
    result
}

/// [`connect_async`] on the system bus from a plain thread (its own runtime).
pub fn connect(cfg: &EapConfig, ssid: &str) -> Result<(), ConnectError> {
    let (cfg, ssid) = (cfg.clone(), ssid.to_string());
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| ConnectError::Other(e.to_string()))?;
        rt.block_on(async {
            let conn = Connection::system().await.map_err(|e| ConnectError::Other(e.to_string()))?;
            connect_async(&conn, &cfg, &ssid).await
        })
    })
    .join()
    .unwrap_or_else(|_| Err(ConnectError::Other("the connection thread panicked".into())))
}
