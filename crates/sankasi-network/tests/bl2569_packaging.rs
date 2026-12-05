//! BL2558, BL2569: what the image installs says what the code says: NetworkManager's connectivity check is the daemon's address and
//! interval, and the offline route unit installs the route the crate's tests prove gives EHOSTUNREACH.
use sankasi_network::{connectivity, route};
use std::path::Path;

fn image(file: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../image").join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

#[test]
fn bl2558_the_networkmanager_drop_in_is_the_probe_url_and_interval_of_the_code() {
    assert_eq!(image("NetworkManager/20-sankasi-connectivity.conf"), connectivity::networkmanager_dropin());
}

#[test]
fn bl2569_the_offline_route_unit_installs_the_route_of_the_code_before_the_network_comes_up() {
    let unit = image("systemd/system/sankasi-offline-route.service");
    let lines: Vec<&str> = unit.lines().filter(|l| l.starts_with("ExecStart=")).collect();
    let want: Vec<String> = route::ip_arguments().iter().map(|a| a.join(" ")).collect();
    assert_eq!(lines.len(), 2, "{unit}");
    for (line, want) in lines.iter().zip(&want) {
        assert!(line.ends_with(&format!("/usr/sbin/ip {want}")), "{line} vs {want}");
    }
    assert!(lines[1].starts_with("ExecStart=-"), "IPv6 may be disabled: its failure must not fail the unit");
    assert!(unit.contains("Before=network.target") && unit.contains("Type=oneshot"));
}

#[test]
fn bl2558_the_session_unit_runs_the_daemon_and_is_enabled_by_the_package_scripts() {
    assert!(image("systemd/user/sankasi-connectivityd.service").contains("ExecStart=/usr/bin/sankasi-connectivityd"));
    for script in ["build-deb.sh", "build-unified-deb.sh"] {
        let s = image(script);
        for needle in ["sankasi-connectivityd", "sankasi-offline-route.service", "20-sankasi-connectivity.conf", "default.target.wants"] {
            assert!(s.contains(needle), "{script} must install {needle}");
        }
    }
}
