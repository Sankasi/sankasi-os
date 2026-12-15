//! BL9788 (owner/wifi-false-warning): the owner's PC5 showed the red Wi-Fi warning
//! triangle while the internet worked. The shipped daemon now bases the warning only
//! on NetworkManager's connectivity after a FRESH check (`nmcli networking
//! connectivity check`), re-checks on DNS/route changes and every 60 s (5 s while a
//! warning is up), and clears the mark when connectivity returns. These tests run the
//! real daemon loop with a stand-in nmcli (a script answering from a verdict file),
//! an unreachable probe URL and a fake sysfs, and read the published network-state.
use sankasi_network::{
    connectivity::{NmConnectivity, Probe},
    daemon::{self, Config},
    presence::{self, Presence},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// The pure gate: NM full/unknown never warns, none/limited do, no link is Offline.
#[test]
fn bl9788_warning_only_on_nm_none_or_limited() {
    use presence::derive_gated as g;
    assert_eq!(g(true, Some(NmConnectivity::Full), Some(&Probe::Unreachable)), Presence::Online,
        "a blocked probe must not warn while NM says full (the owner's false triangle)");
    assert_eq!(g(true, Some(NmConnectivity::Unknown), Some(&Probe::Unreachable)), Presence::Online);
    assert_eq!(g(true, None, Some(&Probe::Unreachable)), Presence::Online, "no NM verdict: no warning");
    assert_eq!(g(true, Some(NmConnectivity::None), Some(&Probe::Online)), Presence::NoInternet);
    assert_eq!(g(true, Some(NmConnectivity::Limited), Some(&Probe::Online)), Presence::NoInternet);
    assert_eq!(g(true, Some(NmConnectivity::Limited), Some(&Probe::DnsFailure)), Presence::DnsFailure);
    assert_eq!(g(true, Some(NmConnectivity::Portal), Some(&Probe::Online)), Presence::Portal);
    assert_eq!(g(false, Some(NmConnectivity::Full), None), Presence::Offline);
}

struct Tmp(tempfile::TempDir);
impl Tmp {
    fn new() -> Tmp {
        Tmp(tempfile::tempdir().unwrap())
    }
    fn path(&self) -> PathBuf {
        self.0.path().to_path_buf()
    }
}

fn state_presence(runtime: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(runtime.join("sankasi/network-state")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.get("presence").and_then(|p| p.as_str()).map(|s| s.to_string())
}

async fn wait_presence(runtime: &std::path::Path, want: &str, cap: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < cap {
        if state_presence(runtime).as_deref() == Some(want) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

#[tokio::test]
async fn bl9788_daemon_gates_the_warning_on_nm_and_clears_it_on_recovery() {
    let tmp = Tmp::new();
    let root = tmp.path();
    let runtime = root.join("runtime");
    let sysfs = root.join("sys");
    std::fs::create_dir_all(sysfs.join("eth0")).unwrap();
    std::fs::write(sysfs.join("eth0/carrier"), "1").unwrap();
    let verdict = root.join("verdict");
    let count = root.join("count");
    std::fs::write(&verdict, "full\n").unwrap();
    std::fs::write(&count, "").unwrap();
    let nmcli = root.join("nmcli");
    std::fs::write(&nmcli, "#!/bin/sh\necho check >> \"$BL9788_COUNT\"\ncat \"$BL9788_VERDICT\"\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&nmcli, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::env::set_var("BL9788_VERDICT", &verdict);
    std::env::set_var("BL9788_COUNT", &count);
    let resolv = root.join("resolv.conf");
    let route = root.join("route");
    std::fs::write(&resolv, "nameserver 10.0.0.1\n").unwrap();
    std::fs::write(&route, "Iface Destination Gateway\n").unwrap();
    let cfg = Config {
        // nothing listens here: the HTTP probe always fails, as on the owner's PC5
        probe_url: "http://127.0.0.1:1/check".into(),
        runtime_dir: runtime.clone(),
        sys_class_net: sysfs,
        interval: Duration::from_millis(300),
        tick: Duration::from_millis(100),
        opener: "true".into(),
        nmcli: nmcli.clone(),
        resolv_conf: resolv.clone(),
        proc_route: route.clone(),
    };
    let handle = tokio::spawn(daemon::run(cfg, None));
    // 1. probe fails but NM says full: NO warning (the false triangle is gone)
    assert!(wait_presence(&runtime, "online", Duration::from_secs(5)).await,
        "working internet per NM must show online despite the failing probe, got {:?}", state_presence(&runtime));
    // 2. NM says none after a fresh check: the warning appears
    std::fs::write(&verdict, "none\n").unwrap();
    assert!(wait_presence(&runtime, "no-internet", Duration::from_secs(5)).await,
        "NM none must warn, got {:?}", state_presence(&runtime));
    // 3. connectivity returns: the mark clears (5 s re-check while a warning is up)
    std::fs::write(&verdict, "full\n").unwrap();
    assert!(wait_presence(&runtime, "online", Duration::from_secs(10)).await,
        "recovered connectivity must clear the warning, got {:?}", state_presence(&runtime));
    // 4. a DNS change asks for a fresh check at once: warn again, then a resolv.conf
    //    edit with NM full clears it without waiting for the 60 s tick
    std::fs::write(&verdict, "none\n").unwrap();
    assert!(wait_presence(&runtime, "no-internet", Duration::from_secs(5)).await);
    std::fs::write(&verdict, "full\n").unwrap();
    std::fs::write(&resolv, "nameserver 10.0.0.2\n").unwrap();
    assert!(wait_presence(&runtime, "online", Duration::from_secs(3)).await,
        "a DNS change must trigger the fresh check that clears the warning, got {:?}", state_presence(&runtime));
    let checks = std::fs::read_to_string(&count).unwrap().lines().count();
    assert!(checks >= 4, "the fresh NM check ran for each phase: {checks}");
    handle.abort();
}
