//! BL2569: the offline state model.
//!
//! [`derive`] turns what the machine can see (is a link up, what the probe answered) into a [`Presence`]; the status carries the texts the top
//! bar and the network popover show, and [`write_state`] publishes it as `sankasi/network-state` in the runtime directory, which the bar
//! polls (every 200 ms, so a change shows within the 2 s of the row).
use crate::connectivity::{Probe, PORTAL_TOOLTIP};
use std::{fs, io, path::Path};

pub const NO_INTERNET_TOOLTIP: &str = "No internet connection";
/// The network popover subtitle when the link is up but names do not resolve.
pub const DNS_FAILURE_SUBTITLE: &str = "Connected, no internet";
/// The exclamation overlay on the Wi-Fi icon: an 8 px triangle in `danger` at the bottom-right of the 22 px icon.
pub const OVERLAY_SIZE_PX: u32 = 8;
pub const ICON_SIZE_PX: u32 = 22;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// No link at all.
    Offline,
    /// A link, but nothing answers.
    NoInternet,
    /// A link, and names do not resolve.
    DnsFailure,
    /// A captive portal answers instead of the internet.
    Portal,
    Online,
}

impl Presence {
    pub fn key(self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::NoInternet => "no-internet",
            Self::DnsFailure => "dns-failure",
            Self::Portal => "portal",
            Self::Online => "online",
        }
    }
    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Offline, Self::NoInternet, Self::DnsFailure, Self::Portal, Self::Online].into_iter().find(|p| p.key() == key)
    }
}

/// Which mark the top-bar Wi-Fi icon carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    /// BL2569: an 8 px `danger` triangle with an exclamation mark.
    NoInternet,
    /// BL2558: the 10 px warning triangle that stays after the login window was closed without logging in.
    PortalWarning,
}

/// What the top bar and the network popover show: the presence, and whether the login window was closed without logging in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetworkStatus {
    pub presence: Presence,
    pub portal_warning: bool,
}

impl Default for NetworkStatus {
    fn default() -> Self {
        Self { presence: Presence::Online, portal_warning: false }
    }
}

impl NetworkStatus {
    pub fn new(presence: Presence, portal_warning: bool) -> Self {
        Self { presence, portal_warning: portal_warning && presence == Presence::Portal }
    }
    pub fn overlay(self) -> Option<Overlay> {
        match self.presence {
            Presence::Offline | Presence::NoInternet | Presence::DnsFailure => Some(Overlay::NoInternet),
            Presence::Portal if self.portal_warning => Some(Overlay::PortalWarning),
            _ => None,
        }
    }
    /// The top-bar tooltip, `None` when the icon has nothing to add.
    pub fn tooltip(self) -> Option<&'static str> {
        self.overlay().map(|o| match o {
            Overlay::NoInternet => NO_INTERNET_TOOLTIP,
            Overlay::PortalWarning => PORTAL_TOOLTIP,
        })
    }
    /// The subtitle of the connected network in the network popover.
    pub fn popover_subtitle(self) -> Option<&'static str> {
        (self.presence == Presence::DnsFailure).then_some(DNS_FAILURE_SUBTITLE)
    }
    /// The status the bar polls, `None` when the file is absent or unreadable.
    pub fn read(runtime_dir: &Path) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(runtime_dir.join("sankasi/network-state")).ok()?).ok()?;
        Some(Self::new(Presence::from_key(v.get("presence")?.as_str()?)?, v.get("portal_warning").and_then(|b| b.as_bool()).unwrap_or(false)))
    }
}

/// `link_up`: any interface but loopback has a carrier. `probe`: the last answer (ignored without a link).
pub fn derive(link_up: bool, probe: Option<&Probe>) -> Presence {
    if !link_up {
        return Presence::Offline;
    }
    match probe {
        Some(Probe::Online) | None => Presence::Online,
        Some(Probe::Portal { .. }) => Presence::Portal,
        Some(Probe::DnsFailure) => Presence::DnsFailure,
        Some(Probe::Unreachable) => Presence::NoInternet,
    }
}

/// BL9788 (owner/wifi-false-warning): the warning is based ONLY on NetworkManager's
/// connectivity after a fresh check — none or limited (portal included). While NM
/// says full (or has no verdict), a failing HTTP probe never warns: the owner's PC5
/// reached the internet while our probe host did not answer, and the triangle lied.
/// With NM none/limited the probe only picks the mark's flavour (portal vs DNS vs
/// no internet); with no link at all the state is Offline as before.
pub fn derive_gated(link_up: bool, nm: Option<crate::connectivity::NmConnectivity>, probe: Option<&Probe>) -> Presence {
    use crate::connectivity::NmConnectivity as Nm;
    if !link_up {
        return Presence::Offline;
    }
    match nm {
        Some(Nm::Full) | Some(Nm::Unknown) | None => Presence::Online,
        Some(Nm::None) => Presence::NoInternet,
        Some(Nm::Portal) => Presence::Portal,
        Some(Nm::Limited) => match probe {
            Some(Probe::DnsFailure) => Presence::DnsFailure,
            Some(Probe::Portal { .. }) => Presence::Portal,
            _ => Presence::NoInternet,
        },
    }
}

/// Whether an interface under `sys_class_net` (normally `/sys/class/net`) other than loopback is up with a carrier.
pub fn link_up(sys_class_net: &Path) -> bool {
    let Ok(dir) = fs::read_dir(sys_class_net) else {
        return false;
    };
    dir.flatten().any(|e| {
        let name = e.file_name();
        if name == "lo" {
            return false;
        }
        let read = |f: &str| fs::read_to_string(e.path().join(f)).unwrap_or_default().trim().to_string();
        read("carrier") == "1" || read("operstate") == "up"
    })
}

/// The file the bar polls, JSON, written only when it changes (and atomically).
pub fn write_state(runtime_dir: &Path, status: NetworkStatus) -> io::Result<bool> {
    let dir = runtime_dir.join("sankasi");
    fs::create_dir_all(&dir)?;
    let text = serde_json::json!({
        "presence": status.presence.key(),
        "portal_warning": status.portal_warning,
        "overlay": status.overlay().map(|o| match o { Overlay::NoInternet => "no-internet", Overlay::PortalWarning => "portal-warning" }),
        "tooltip": status.tooltip(),
        "subtitle": status.popover_subtitle(),
    })
    .to_string();
    let file = dir.join("network-state");
    if fs::read_to_string(&file).is_ok_and(|old| old == text) {
        return Ok(false);
    }
    let tmp = dir.join("network-state.tmp");
    fs::write(&tmp, &text)?;
    fs::rename(&tmp, &file)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2569_no_link_is_offline_with_the_exclamation_overlay_and_tooltip() {
        let p = derive(false, Some(&Probe::Online));
        assert_eq!(p, Presence::Offline);
        let s = NetworkStatus::new(p, false);
        assert_eq!(s.overlay(), Some(Overlay::NoInternet));
        assert_eq!(s.tooltip(), Some("No internet connection"));
        assert_eq!(s.popover_subtitle(), None);
        assert_eq!((OVERLAY_SIZE_PX, ICON_SIZE_PX), (8, 22));
    }

    #[test]
    fn bl2569_a_dns_failure_says_connected_no_internet_in_the_popover() {
        let p = derive(true, Some(&Probe::DnsFailure));
        assert_eq!(p, Presence::DnsFailure);
        let s = NetworkStatus::new(p, false);
        assert_eq!(s.popover_subtitle(), Some("Connected, no internet"));
        assert_eq!(s.tooltip(), Some("No internet connection"));
        assert_eq!(s.overlay(), Some(Overlay::NoInternet));
        assert_eq!(derive(true, Some(&Probe::Unreachable)), Presence::NoInternet);
        assert_eq!(NetworkStatus::new(Presence::NoInternet, false).popover_subtitle(), None);
    }

    #[test]
    fn bl2569_online_and_portal_have_no_exclamation_overlay() {
        assert_eq!(derive(true, Some(&Probe::Online)), Presence::Online);
        assert_eq!(derive(true, None), Presence::Online, "before the first probe a link counts as online");
        let portal = derive(true, Some(&Probe::Portal { login_url: "u".into() }));
        assert_eq!(portal, Presence::Portal);
        // the login window is open: no mark yet; closed without logging in: the 10 px warning triangle
        assert_eq!(NetworkStatus::new(portal, false).overlay(), None);
        assert_eq!(NetworkStatus::new(portal, true).overlay(), Some(Overlay::PortalWarning));
        assert_eq!(NetworkStatus::new(portal, true).tooltip(), Some("Wi-Fi login required"));
        assert_eq!(NetworkStatus::new(Presence::Online, true).overlay(), None, "a warning without a portal is ignored");
        assert_eq!(NetworkStatus::new(Presence::Online, false).tooltip(), None);
    }

    #[test]
    fn bl2569_the_link_is_read_from_sysfs_carriers_ignoring_loopback() {
        let d = tempfile::tempdir().unwrap();
        let mk = |n: &str, carrier: &str, oper: &str| {
            fs::create_dir(d.path().join(n)).unwrap();
            fs::write(d.path().join(n).join("carrier"), carrier).unwrap();
            fs::write(d.path().join(n).join("operstate"), oper).unwrap();
        };
        assert!(!link_up(d.path()));
        mk("lo", "1\n", "unknown\n");
        mk("wlan0", "0\n", "down\n");
        assert!(!link_up(d.path()), "loopback never counts");
        mk("eth0", "1\n", "up\n");
        assert!(link_up(d.path()));
        assert!(!link_up(&d.path().join("missing")));
    }

    #[test]
    fn bl2569_the_state_file_is_written_when_it_changes_and_clears_with_the_overlay() {
        let d = tempfile::tempdir().unwrap();
        assert!(write_state(d.path(), NetworkStatus::new(Presence::Offline, false)).unwrap());
        assert!(!write_state(d.path(), NetworkStatus::new(Presence::Offline, false)).unwrap(), "unchanged: no rewrite");
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(d.path().join("sankasi/network-state")).unwrap()).unwrap();
        assert_eq!(v["presence"], "offline");
        assert_eq!(v["overlay"], "no-internet");
        assert_eq!(v["tooltip"], "No internet connection");
        assert!(write_state(d.path(), NetworkStatus::new(Presence::Online, false)).unwrap());
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(d.path().join("sankasi/network-state")).unwrap()).unwrap();
        assert_eq!((v["overlay"].clone(), v["tooltip"].clone()), (serde_json::Value::Null, serde_json::Value::Null));
        assert_eq!(NetworkStatus::read(d.path()), Some(NetworkStatus::default()));
        write_state(d.path(), NetworkStatus::new(Presence::Portal, true)).unwrap();
        assert_eq!(NetworkStatus::read(d.path()), Some(NetworkStatus { presence: Presence::Portal, portal_warning: true }));
        assert_eq!(NetworkStatus::read(&d.path().join("missing")), None);
    }
}
