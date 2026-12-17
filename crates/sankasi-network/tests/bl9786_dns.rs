//! BL9786: NetworkManager must own DNS across link changes.

const DNS_CONF: &str = include_str!("../../../image/NetworkManager/10-sankasi-dns.conf");

#[test]
fn bl9786_networkmanager_owns_resolver_configuration() {
    assert!(DNS_CONF.contains("[main]"));
    assert!(DNS_CONF.contains("dns=default"));
    assert!(DNS_CONF.contains("rc-manager=symlink"));
    assert!(!DNS_CONF.contains("dhcpcd"), "dhcpcd must not manage resolv.conf");
}

#[test]
fn bl9786_both_image_builds_ship_the_dns_dropin() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for path in ["image/build-deb.sh", "image/build-unified-deb.sh"] {
        let script = std::fs::read_to_string(root.join(path)).unwrap();
        assert!(script.contains("10-sankasi-dns.conf"), "{path} must install the NM DNS drop-in");
    }
}
