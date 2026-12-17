//! BL9794 (owner/connectivity-check-uri): the shipped connectivity endpoint must
//! be REAL. The old `connectivity.sankasi.os` host does not exist, so every
//! machine reported NetworkManager connectivity "limited" and the bar showed a
//! Wi-Fi warning forever. These are the CI checks the row asks for: the shipped
//! URI resolves and returns the expected body, the fallback works, the shipped
//! drop-in and the daemon's generated one agree (with `response=` set), and a
//! portal answer is still a portal.

use sankasi_network::connectivity::{
    self, Probe, FALLBACK_RESPONSE, FALLBACK_URL, PROBE_RESPONSE, PROBE_URL,
};
use std::time::Duration;

const SHIPPED_CONF: &str = include_str!("../../../image/NetworkManager/20-sankasi-connectivity.conf");

/// The CI check: the primary URI resolves and returns exactly the expected body
/// (probe = Online), and so does the fallback.
#[test]
fn bl9794_the_shipped_uris_resolve_and_return_the_expected_body() {
    assert_eq!(
        connectivity::probe(PROBE_URL, Duration::from_secs(15)),
        Probe::Online,
        "{PROBE_URL} must resolve and return {PROBE_RESPONSE:?}"
    );
    assert_eq!(
        connectivity::probe(FALLBACK_URL, Duration::from_secs(15)),
        Probe::Online,
        "{FALLBACK_URL} must resolve and return {FALLBACK_RESPONSE:?}"
    );
    assert_eq!(connectivity::probe_with_fallback(Duration::from_secs(15)), Probe::Online);
}

/// The old host is the defect: it must not resolve or answer, and nothing
/// shipped may point at it any more.
#[test]
fn bl9794_the_dead_host_is_gone_from_every_shipped_path() {
    let dead = "http://connectivity.sankasi.os/check";
    assert!(
        matches!(connectivity::probe(dead, Duration::from_secs(5)), Probe::DnsFailure | Probe::Unreachable),
        "the old host is the defect: it does not exist"
    );
    assert!(!SHIPPED_CONF.contains("connectivity.sankasi.os"), "the shipped drop-in must not name the dead host");
    assert!(!connectivity::networkmanager_dropin().contains("connectivity.sankasi.os"));
    assert_ne!(PROBE_URL, dead);
}

/// The shipped drop-in and the daemon's generated one are the same file, with
/// `response=` set — without it NetworkManager expects 204, which the
/// fixed-body endpoint never returns, and connectivity reads "limited".
#[test]
fn bl9794_shipped_dropin_matches_the_generator_and_sets_response() {
    assert_eq!(SHIPPED_CONF, connectivity::networkmanager_dropin(), "the shipped conf and the generator agree");
    assert!(SHIPPED_CONF.contains(&format!("uri={PROBE_URL}")));
    assert!(SHIPPED_CONF.contains(&format!("response={PROBE_RESPONSE}")), "response= must be set");
    assert!(SHIPPED_CONF.contains("interval=30"));
    assert!(SHIPPED_CONF.contains(FALLBACK_URL), "the fallback is documented for operators");
    let (host, port, path) = connectivity::parse_http_url(PROBE_URL).expect("the shipped URI must be a valid HTTP URI");
    assert!(!host.is_empty() && port == 80 && path.starts_with('/'));
}

/// A portal intercepting the probe is still a portal: its page is not the
/// expected body, and its redirect is the login page.
#[test]
fn bl9794_a_portal_answer_is_not_online() {
    assert_eq!(
        connectivity::classify(200, None, "<html>Sign in to the network</html>", PROBE_URL),
        Probe::Portal { login_url: PROBE_URL.into() }
    );
    assert_eq!(
        connectivity::classify(302, Some("http://login.cafe/x"), "", PROBE_URL),
        Probe::Portal { login_url: "http://login.cafe/x".into() }
    );
    assert_eq!(connectivity::classify(204, None, "", PROBE_URL), Probe::Online);
    assert_eq!(connectivity::classify(200, None, PROBE_RESPONSE, PROBE_URL), Probe::Online);
    assert_eq!(connectivity::classify(200, None, FALLBACK_RESPONSE, FALLBACK_URL), Probe::Online);
}
