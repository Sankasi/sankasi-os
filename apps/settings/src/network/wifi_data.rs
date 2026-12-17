//! BL9883 (owner/settings-mac-wifi, P0): the Wi-Fi pane's pure data — what each discovered network's security is,
//! how its signal reads, which sections it belongs to, which devices can tether, and what the pane says when there is
//! no wireless adapter. NetworkManager's D-Bus facts are read in `crate::network::live`; this module only decides
//! what the pane shows, so every rule here is testable without a bus.

use crate::network::{NetworkStatus, Snapshot, WifiNetwork};


/// One consistent Wi-Fi view per paint, from the cached NetworkManager snapshot: the strongest key-management word
/// (`key_mgmt`) seen per SSID, the connected network's band, and every device's type (5 = GSM/phone, 10 = tablet,
/// for tethering).
#[derive(Clone, Debug, Default)]
pub struct WifiInfo {
    pub snap: Snapshot,
    pub key_mgmt: std::collections::HashMap<String, u32>,
    pub band: Option<&'static str>,
    pub devices: Vec<u32>,
}

impl WifiInfo {
    pub fn enterprise_contains(&self, ssid: &str) -> bool {
        self.snap.enterprise.iter().any(|s| s == ssid)
    }

    /// The connected network split into the pane's sections.
    pub fn rows(&self) -> Vec<Net> {
        split_sections(&self.snap.networks, &self.snap.saved, &self.key_mgmt)
    }

    /// The connected access point, if any.
    pub fn connected(&self) -> Option<Net> {
        self.rows().into_iter().find(|r| r.connected)
    }

    /// Devices that could serve as a Personal Hotspot: a phone or tablet tether, and a Wi-Fi adapter that can host.
    pub fn hotspots(&self) -> Vec<Hotspot> {
        hotspots(self.snap.adapter, &self.devices)
    }
}

/// How a network protects its traffic, from the security bits NetworkManager reports on an access point
/// (`RsnFlags | WpaFlags`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecLevel {
    /// No password and no encryption: anyone in range joins.
    Open,
    /// WEP or a bare WPA: breakable.
    Legacy,
    /// WPA/WPA2-PSK or WPA3-SAE: the usual home and office protection.
    Standard,
    /// WPA-Enterprise (802.1X): signed in with a company account.
    Enterprise,
}

impl SecLevel {
    /// Parse from NetworkManager's AccessPoint key-management word (`RsnFlags | WpaFlags`, its key bits:
    /// WPA-PSK 0x100, WPA-Enterprise/802.1X 0x200, WPA3-SAE 0x400). 0 is an open network; an unrecognised
    /// key-management bit is read as legacy rather than as no protection.
    pub fn from_bits(bits: u32) -> SecLevel {
        const WPA_PSK: u32 = 0x100;
        const RSN_8021X: u32 = 0x200;
        const RSN_SAE: u32 = 0x400;
        match bits {
            0 => SecLevel::Open,
            WPA_PSK => SecLevel::Standard,
            RSN_8021X => SecLevel::Enterprise,
            RSN_SAE => SecLevel::Standard,
            _ => SecLevel::Legacy,
        }
    }

    /// The macOS-style warning under a connected network, if its protection calls for one.
    pub fn warning(self) -> Option<&'static str> {
        match self {
            SecLevel::Open => Some("Open Network"),
            SecLevel::Legacy => Some("Weak Security"),
            SecLevel::Standard | SecLevel::Enterprise => None,
        }
    }

    /// The short word a detail line shows.
    pub fn label(self) -> &'static str {
        match self {
            SecLevel::Open => "Open",
            SecLevel::Legacy => "WEP / WPA",
            SecLevel::Standard => "WPA/WPA2/WPA3",
            SecLevel::Enterprise => "802.1X enterprise",
        }
    }
}

/// The sections of the Wi-Fi pane, in order (macOS Wi-Fi, wifi.png).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetSection {
    /// A saved network, in the "Known Network" card.
    Known,
    /// Everything else, in the "Other Networks" card.
    Other,
}

/// A network as the Wi-Fi pane draws it: the access point plus the saved profile's security, grouped into a section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Net {
    pub ssid: String,
    pub signal: u8,
    /// 1–4 signal bars, from [`signal_bars`].
    pub bars: u8,
    pub level: SecLevel,
    pub connected: bool,
    pub known: bool,
    pub section: NetSection,
}

/// Signal strength (0–100) to the 1–4 bars the rows draw.
pub fn signal_bars(strength: u8) -> u8 {
    match strength {
        0..=25 => 1,
        26..=50 => 2,
        51..=75 => 3,
        _ => 4,
    }
}

/// The section a network belongs to: saved networks always lead; the rest follow, strongest first.
pub fn split_sections(nets: &[WifiNetwork], saved: &[String], key_mgmt: &std::collections::HashMap<String, u32>) -> Vec<Net> {
    let mut rows: Vec<Net> = nets
        .iter()
        .map(|n| Net {
            ssid: n.ssid.clone(),
            signal: n.signal_strength,
            bars: signal_bars(n.signal_strength),
            level: SecLevel::from_bits(n.key_mgmt.max(key_mgmt.get(&n.ssid).copied().unwrap_or(0))),
            connected: n.connected,
            known: saved.iter().any(|s| s == &n.ssid),
            section: NetSection::Other,
        })
        .collect();
    // A saved network that is out of range still shows in Known Network.
    for ssid in saved {
        if !rows.iter().any(|r| &r.ssid == ssid) {
            let level = SecLevel::from_bits(key_mgmt.get(ssid).copied().unwrap_or(0));
            rows.push(Net { ssid: ssid.clone(), signal: 0, bars: 1, level, connected: false, known: true, section: NetSection::Other });
        }
    }
    for row in rows.iter_mut() {
        if row.known || row.connected {
            row.section = NetSection::Known;
        }
    }
    rows.sort_by(|a, b| {
        let (ka, kb) = (a.section == NetSection::Known, b.section == NetSection::Known);
        kb.cmp(&ka).then(b.signal.cmp(&a.signal)).then(a.ssid.to_lowercase().cmp(&b.ssid.to_lowercase()))
    });
    rows
}

/// A device that could be used as a Personal Hotspot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hotspot {
    pub name: String,
    pub via: &'static str,
}

/// Tethering devices the machine knows about: a phone or tablet tether (NetworkManager device types 5 = GSM and
/// 10 = tablet), and a Wi-Fi adapter that could host a network.
pub fn hotspots(wireless_adapter: bool, devices: &[u32]) -> Vec<Hotspot> {
    let mut out = Vec::new();
    if devices.iter().any(|k| *k == 5 || *k == 10) {
        out.push(Hotspot { name: "Phone or tablet tether".into(), via: "USB or Bluetooth tethering" });
    }
    if wireless_adapter {
        out.push(Hotspot { name: "Wi-Fi hotspot".into(), via: "Share this computer's internet over Wi-Fi" });
    }
    out
}

/// The master card's description and its Learn More link (BL9883).
pub const MASTER_DESCRIPTION: &str = "Set up Wi-Fi to wirelessly connect this computer to the internet. Turn on Wi-Fi, then choose a network to join.";

/// The Wi-Fi pane's unavailable state: no wireless adapter. (title, body) — appropriate to whether a cable carries
/// the machine's internet.
pub fn unavailable(wired: bool) -> (&'static str, &'static str) {
    if wired {
        ("No Wi-Fi adapter found", "This computer has no wireless hardware, so Wi-Fi is not available. The wired connection keeps working without it.")
    } else {
        ("No Wi-Fi adapter found", "This computer has no wireless hardware, so Wi-Fi is not available. Plug in a USB Wi-Fi adapter to join wireless networks.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(nets: Vec<WifiNetwork>, saved: Vec<&str>, bits: &[( &str, u32)]) -> WifiInfo {
        let key_mgmt = bits.iter().map(|(s, b)| ((*s).to_string(), *b)).collect();
        WifiInfo { snap: Snapshot { networks: nets, saved: saved.iter().map(|s| s.to_string()).collect(), adapter: true, ..Default::default() }, key_mgmt, ..Default::default() }
    }

    #[test]
    fn security_levels_come_from_nm_bits() {
        assert_eq!(SecLevel::from_bits(0), SecLevel::Open);
        assert_eq!(SecLevel::from_bits(0), SecLevel::Open);
        assert_eq!(SecLevel::from_bits(0x100), SecLevel::Standard, "WPA/WPA2-PSK");
        assert_eq!(SecLevel::from_bits(0x200), SecLevel::Enterprise, "802.1X");
        assert_eq!(SecLevel::from_bits(0x400), SecLevel::Standard, "WPA3-SAE");
        assert_eq!(SecLevel::from_bits(0x100 | 0x400), SecLevel::Legacy, "an unknown key-management bit is not read as safe");
    }

    #[test]
    fn weak_security_is_warned_about() {
        assert_eq!(SecLevel::Open.warning(), Some("Open Network"));
        assert_eq!(SecLevel::Legacy.warning(), Some("Weak Security"));
        assert_eq!(SecLevel::Standard.warning(), None);
        assert_eq!(SecLevel::Enterprise.warning(), None);
    }

    #[test]
    fn saved_and_connected_lead_known_then_others_by_signal() {
        let nets = vec![
            WifiNetwork { ssid: "Awld".into(), signal_strength: 70, secured: true, connected: false, key_mgmt: 0 },
            WifiNetwork { ssid: "HomeNetwork".into(), signal_strength: 40, secured: true, connected: true, key_mgmt: 0 },
            WifiNetwork { ssid: "Zeta".into(), signal_strength: 90, secured: false, connected: false, key_mgmt: 0 },
            WifiNetwork { ssid: "alpha".into(), signal_strength: 90, secured: true, connected: false, key_mgmt: 0x100 },
            WifiNetwork { ssid: "OldSaved".into(), signal_strength: 0, secured: true, connected: false, key_mgmt: 0 },
        ];
        let info = snap(nets, vec!["HomeNetwork", "OldSaved"], &[("alpha", 0x100)]);
        let rows = info.rows();
        let known: Vec<_> = rows.iter().filter(|r| r.section == NetSection::Known).map(|r| r.ssid.as_str()).collect();
        assert_eq!(known, ["HomeNetwork", "OldSaved"], "saved and connected networks lead Known Network");
        let other: Vec<_> = rows.iter().filter(|r| r.section == NetSection::Other).map(|r| (r.ssid.as_str(), r.signal)).collect();
        assert_eq!(other, [("alpha", 90), ("Zeta", 90), ("Awld", 70)], "others by signal, then name");
        assert_eq!(rows.iter().find(|r| r.ssid == "alpha").unwrap().level, SecLevel::Standard);
        assert_eq!(info.connected().unwrap().ssid, "HomeNetwork");
    }

    #[test]
    fn bars_map_quartiles() {
        assert_eq!(signal_bars(0), 1);
        assert_eq!(signal_bars(25), 1);
        assert_eq!(signal_bars(50), 2);
        assert_eq!(signal_bars(75), 3);
        assert_eq!(signal_bars(100), 4);
    }

    #[test]
    fn hotspots_list_phone_tether_and_hosting_adapter() {
        assert_eq!(hotspots(true, &[1, 5]), vec![Hotspot { name: "Phone or tablet tether".into(), via: "USB or Bluetooth tethering" }, Hotspot { name: "Wi-Fi hotspot".into(), via: "Share this computer's internet over Wi-Fi" }]);
        assert!(hotspots(false, &[]).is_empty(), "no adapter and no phone: nothing to tether");
        assert_eq!(hotspots(true, &[]).len(), 1);
    }

    #[test]
    fn unavailable_state_is_appropriate() {
        assert!(unavailable(true).1.contains("wired"));
        assert!(unavailable(false).1.contains("USB Wi-Fi adapter"));
        assert_eq!(unavailable(true).0, unavailable(false).0);
    }
}
