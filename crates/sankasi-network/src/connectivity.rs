//! BL2558: captive portal detection.
//!
//! A probe is an HTTP GET of [`PROBE_URL`]. Status 204, or status 200 whose body is the endpoint's expected response text, means the internet
//! is reachable; any other answer is a portal (the redirect target, when the answer carries one, is the login page). [`PortalWatcher`] is the
//! state machine on top of it, driven by the caller's clock so the 30 s interval and the 2 s deadline are tested without waiting.
//!
//! BL9794 (owner/connectivity-check-uri): the old `connectivity.sankasi.os` host does not exist, so every machine reported "limited" and the
//! bar warned forever. The probe and NetworkManager now use a real endpoint with its expected body ([`PROBE_RESPONSE`]); when the primary is
//! unreachable the daemon falls back to [`FALLBACK_URL`].
use std::{
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};

/// The primary connectivity endpoint — a real host returning a fixed body (the
/// endpoint the owner verified by hand on PC5). Plain http: a captive portal
/// cannot present a certificate for it.
pub const PROBE_URL: &str = "http://nmcheck.gnome.org/check_network_status.txt";
/// The exact body [`PROBE_URL`] returns; NetworkManager's `response=` and the
/// daemon's portal classification both match it.
pub const PROBE_RESPONSE: &str = "NetworkManager is online";
/// The fallback endpoint the daemon probes when the primary does not resolve
/// or answer (a portal answering the primary is still a portal, not a fallback
/// case). Also documented in the shipped NetworkManager drop-in.
pub const FALLBACK_URL: &str = "http://www.msftconnecttest.com/connecttest.txt";
/// The exact body [`FALLBACK_URL`] returns.
pub const FALLBACK_RESPONSE: &str = "Microsoft Connect Test";
pub const PROBE_INTERVAL: Duration = Duration::from_secs(30);

/// The body a probe URL must return for status 200 to mean "online". Unknown
/// URLs (a test rig's `SANKASI_PROBE_URL`) keep the original 204-only rule.
pub fn expected_response(url: &str) -> &'static str {
    if url == PROBE_URL {
        PROBE_RESPONSE
    } else if url == FALLBACK_URL {
        FALLBACK_RESPONSE
    } else {
        ""
    }
}

/// BL9788 (owner/wifi-false-warning): run NM's FRESH connectivity check
/// (`nmcli networking connectivity check` re-probes and answers), not the cached
/// general field. The warning triangle is based on this, not on our HTTP probe
/// alone: a probe the network blocks must not warn while NM says full.
/// `None` when nmcli is unavailable or refuses — an unknown verdict never warns
/// (the row: warning only on none/limited).
pub fn nm_connectivity_check(nmcli: &std::path::Path) -> Option<NmConnectivity> {
    let out = std::process::Command::new(nmcli)
        .env("LC_ALL", "C")
        .args(["networking", "connectivity", "check"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(match String::from_utf8_lossy(&out.stdout).trim().to_lowercase().as_str() {
        "full" => NmConnectivity::Full,
        "limited" => NmConnectivity::Limited,
        "portal" => NmConnectivity::Portal,
        "none" => NmConnectivity::None,
        _ => NmConnectivity::Unknown,
    })
}
/// From the probe that finds the portal to the login being offered.
pub const OPEN_DEADLINE: Duration = Duration::from_secs(2);
/// Tooltip of the top-bar warning triangle that stays after the window is closed without logging in.
pub const PORTAL_TOOLTIP: &str = "Wi-Fi login required";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    /// 204: the internet is reachable.
    Online,
    /// Anything but 204: a portal answered. `login_url` is its redirect target, or the probe URL when it gave none.
    Portal { login_url: String },
    /// The probe host did not resolve.
    DnsFailure,
    /// The host resolved but nothing answered.
    Unreachable,
}

/// BL9794: 204, or 200 with the endpoint's expected body, is online; anything
/// else is a portal (its redirect target, or the probe URL when it gave none).
pub fn classify(status: u16, location: Option<&str>, body: &str, probe_url: &str) -> Probe {
    let expected = expected_response(probe_url);
    if status == 204 || (status == 200 && !expected.is_empty() && body.trim() == expected) {
        Probe::Online
    } else {
        let login = location.map(str::trim).filter(|l| !l.is_empty()).unwrap_or(probe_url);
        Probe::Portal { login_url: login.to_string() }
    }
}

/// `http://host[:port]/path` into its parts (only plain http is probed: a portal cannot be reached over a certificate it cannot make).
pub fn parse_http_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().ok()?),
        None => (authority, 80),
    };
    if host.is_empty() {
        return None;
    }
    Some((host.to_string(), port, path.to_string()))
}

/// The status code and `Location` of the head of an HTTP response.
pub fn parse_response_head(head: &str) -> Option<(u16, Option<String>)> {
    let mut lines = head.split("\r\n");
    let status = lines.next()?.split_whitespace().nth(1)?.parse().ok()?;
    let location = lines
        .take_while(|l| !l.is_empty())
        .find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("location")).map(|(_, v)| v.trim().to_string()));
    Some((status, location))
}

pub fn probe(url: &str, timeout: Duration) -> Probe {
    let Some((host, port, path)) = parse_http_url(url) else {
        return Probe::Unreachable;
    };
    let addrs: Vec<_> = match (host.as_str(), port).to_socket_addrs() {
        Ok(a) => a.collect(),
        Err(_) => return Probe::DnsFailure,
    };
    if addrs.is_empty() {
        return Probe::DnsFailure;
    }
    let Some(mut stream) = addrs.iter().find_map(|a| TcpStream::connect_timeout(a, timeout).ok()) else {
        return Probe::Unreachable;
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nUser-Agent: sankasi-connectivity/1\r\nAccept: */*\r\n\r\n");
    if stream.write_all(request.as_bytes()).is_err() {
        return Probe::Unreachable;
    }
    // BL9794: read the head AND the body — the expected response text decides
    // online vs portal. The expected bodies are short; 16 KiB caps a portal page.
    let mut raw = Vec::new();
    let mut buf = [0u8; 1024];
    let mut head_end = None;
    while raw.len() < 16 * 1024 {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if head_end.is_none() {
                    if let Some(i) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        head_end = Some(i + 4);
                        // a short expected body may already be complete; keep
                        // reading only until the connection closes or the cap
                        if raw.len() - (i + 4) >= expected_response(url).len() && !expected_response(url).is_empty() {
                            break;
                        }
                    }
                }
            }
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = match head_end {
        Some(i) => (&text[..i], &text[i..]),
        None => (text.as_ref(), ""),
    };
    match parse_response_head(head) {
        Some((status, location)) => classify(status, location.as_deref(), body, url),
        None => Probe::Unreachable,
    }
}

/// BL9794: probe the primary endpoint; when it does not resolve or answer,
/// probe the fallback. A portal answering the primary is a portal — the
/// fallback is only for an unreachable primary, never a way to dodge a login.
pub fn probe_with_fallback(timeout: Duration) -> Probe {
    match probe(PROBE_URL, timeout) {
        Probe::DnsFailure | Probe::Unreachable => probe(FALLBACK_URL, timeout),
        other => other,
    }
}

/// What the watcher asks its caller to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Offer the login page (see `portal`): a notification whose action opens this address in the default browser.
    OpenLoginWindow { url: String },
    CloseLoginWindow,
    /// Show (true) or hide (false) the top-bar warning triangle.
    Warning(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Unknown,
    Online,
    /// The portal was found and its window is open.
    WindowOpen,
    /// The window was closed without logging in: the warning stays until the internet answers.
    Dismissed,
    Failing,
}

pub struct PortalWatcher {
    phase: Phase,
    next_probe: Instant,
    interval: Duration,
}

impl PortalWatcher {
    /// A new watcher probes at once, then every [`PROBE_INTERVAL`].
    pub fn new(now: Instant) -> Self {
        Self::with_interval(now, PROBE_INTERVAL)
    }
    /// The same with another interval (tests and the daemon's override).
    pub fn with_interval(now: Instant, interval: Duration) -> Self {
        Self { phase: Phase::Unknown, next_probe: now, interval }
    }
    pub fn probe_due(&self, now: Instant) -> bool {
        now >= self.next_probe
    }
    pub fn next_probe_at(&self) -> Instant {
        self.next_probe
    }
    pub fn warning(&self) -> bool {
        self.phase == Phase::Dismissed
    }
    pub fn window_open(&self) -> bool {
        self.phase == Phase::WindowOpen
    }
    /// A link came up or the network changed: forget a portal of the old network and probe at once.
    pub fn link_changed(&mut self, now: Instant) -> Vec<Effect> {
        let was = self.phase;
        self.phase = Phase::Unknown;
        self.next_probe = now;
        match was {
            Phase::WindowOpen => vec![Effect::CloseLoginWindow],
            Phase::Dismissed => vec![Effect::Warning(false)],
            _ => Vec::new(),
        }
    }
    pub fn on_probe(&mut self, now: Instant, result: Probe) -> Vec<Effect> {
        self.next_probe = now + self.interval;
        match (self.phase, result) {
            (Phase::WindowOpen | Phase::Dismissed, Probe::Portal { .. }) => Vec::new(),
            (_, Probe::Portal { login_url }) => {
                self.phase = Phase::WindowOpen;
                vec![Effect::OpenLoginWindow { url: login_url }]
            }
            (Phase::WindowOpen, Probe::Online) => {
                self.phase = Phase::Online;
                vec![Effect::CloseLoginWindow]
            }
            (Phase::Dismissed, Probe::Online) => {
                self.phase = Phase::Online;
                vec![Effect::Warning(false)]
            }
            (_, Probe::Online) => {
                self.phase = Phase::Online;
                Vec::new()
            }
            // A failed probe says nothing about a portal that is already known.
            (Phase::WindowOpen | Phase::Dismissed, _) => Vec::new(),
            (_, _) => {
                self.phase = Phase::Failing;
                Vec::new()
            }
        }
    }
    /// The user closed the login window.
    pub fn on_window_closed(&mut self) -> Vec<Effect> {
        if self.phase == Phase::WindowOpen {
            self.phase = Phase::Dismissed;
            vec![Effect::Warning(true)]
        } else {
            Vec::new()
        }
    }
}

/// NetworkManager's own connectivity check, set to the same URL, expected body and interval so its `Connectivity` property agrees with ours
/// (`/etc/NetworkManager/conf.d/20-sankasi-connectivity.conf`). BL9794: `response=` is set — without it NetworkManager expects status 204,
/// which the fixed-body endpoint does not return, and every machine reads "limited". The fallback endpoint is documented for operators;
/// NetworkManager checks one uri, and the connectivity daemon probes the fallback automatically when the primary is unreachable.
pub fn networkmanager_dropin() -> String {
    format!(
        "[connectivity]\nenabled=true\nuri={PROBE_URL}\nresponse={PROBE_RESPONSE}\ninterval={}\n\
         # Fallback (the connectivity daemon probes it automatically when the primary is unreachable):\n\
         # uri={FALLBACK_URL}\n\
         # response={FALLBACK_RESPONSE}\n",
        PROBE_INTERVAL.as_secs()
    )
}

/// NetworkManager's `Connectivity` property values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NmConnectivity {
    Unknown,
    None,
    Portal,
    Limited,
    Full,
}

impl NmConnectivity {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::None,
            2 => Self::Portal,
            3 => Self::Limited,
            4 => Self::Full,
            _ => Self::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t0() -> Instant {
        Instant::now()
    }

    #[test]
    fn bl2558_only_204_is_online_anything_else_is_a_portal_with_its_redirect() {
        assert_eq!(classify(204, None, "", PROBE_URL), Probe::Online);
        // BL9794: 200 with the endpoint's expected body is online too
        assert_eq!(classify(200, None, PROBE_RESPONSE, PROBE_URL), Probe::Online);
        assert_eq!(classify(200, None, "<html>portal</html>", PROBE_URL), Probe::Portal { login_url: PROBE_URL.into() });
        assert_eq!(classify(200, None, "", PROBE_URL), Probe::Portal { login_url: PROBE_URL.into() });
        assert_eq!(classify(302, Some(" http://login.cafe/x "), "", PROBE_URL), Probe::Portal { login_url: "http://login.cafe/x".into() });
        assert_eq!(classify(302, Some(""), "", PROBE_URL), Probe::Portal { login_url: PROBE_URL.into() });
        // an unknown URL (a test rig) keeps the 204-only rule
        assert_eq!(classify(200, None, PROBE_RESPONSE, "http://127.0.0.1:1/check"), Probe::Portal { login_url: "http://127.0.0.1:1/check".into() });
    }

    #[test]
    fn bl2558_urls_and_response_heads_are_parsed() {
        assert_eq!(parse_http_url(PROBE_URL), Some(("nmcheck.gnome.org".into(), 80, "/check_network_status.txt".into())));
        assert_eq!(parse_http_url("http://127.0.0.1:8080"), Some(("127.0.0.1".into(), 8080, "/".into())));
        assert_eq!(parse_http_url("https://x/"), None);
        assert_eq!(parse_response_head("HTTP/1.1 204 No Content\r\nX: y\r\n\r\n"), Some((204, None)));
        assert_eq!(
            parse_response_head("HTTP/1.1 302 Found\r\nLOCATION: http://p/login\r\n\r\n"),
            Some((302, Some("http://p/login".into())))
        );
        assert_eq!(parse_response_head("garbage"), None);
    }

    #[test]
    fn bl2558_the_probe_interval_is_30_seconds() {
        assert_eq!(PROBE_INTERVAL, Duration::from_secs(30));
        assert_eq!(PORTAL_TOOLTIP, "Wi-Fi login required");
        assert!(networkmanager_dropin().contains("interval=30") && networkmanager_dropin().contains(PROBE_URL));
        assert!(networkmanager_dropin().contains(&format!("response={PROBE_RESPONSE}")), "BL9794: NM must expect the endpoint's body");
    }

    #[test]
    fn bl2558_a_portal_opens_the_window_closing_it_keeps_the_warning_and_the_30_second_reprobe_does_not_reopen() {
        let t = t0();
        let mut w = PortalWatcher::new(t);
        assert!(w.probe_due(t), "a new watcher probes at once");
        let login = Probe::Portal { login_url: "http://login.cafe/".into() };
        assert_eq!(w.on_probe(t, login.clone()), vec![Effect::OpenLoginWindow { url: "http://login.cafe/".into() }]);
        assert!(w.window_open() && !w.warning());
        assert_eq!(w.on_window_closed(), vec![Effect::Warning(true)]);
        assert!(w.warning());
        assert!(!w.probe_due(t + Duration::from_secs(29)));
        assert!(w.probe_due(t + Duration::from_secs(30)), "the re-probe is due at 30 s");
        assert_eq!(w.on_probe(t + Duration::from_secs(30), login), Vec::new(), "the portal is known: no second window");
        assert!(w.warning(), "the warning persists");
        // Logging in elsewhere (the next probe answers 204) clears it.
        assert_eq!(w.on_probe(t + Duration::from_secs(60), Probe::Online), vec![Effect::Warning(false)]);
        assert!(!w.warning());
    }

    #[test]
    fn bl2558_a_failed_probe_keeps_a_known_portal_and_logging_in_closes_the_window() {
        let t = t0();
        let mut w = PortalWatcher::new(t);
        w.on_probe(t, Probe::Portal { login_url: "u".into() });
        assert_eq!(w.on_probe(t + PROBE_INTERVAL, Probe::Unreachable), Vec::new());
        assert!(w.window_open());
        assert_eq!(w.on_probe(t + PROBE_INTERVAL * 2, Probe::Online), vec![Effect::CloseLoginWindow]);
        assert_eq!(w.on_window_closed(), Vec::new(), "the window is gone already");
    }

    #[test]
    fn bl2558_a_new_link_drops_the_old_portal_and_probes_at_once() {
        let t = t0();
        let mut w = PortalWatcher::new(t);
        w.on_probe(t, Probe::Portal { login_url: "u".into() });
        w.on_window_closed();
        let later = t + Duration::from_secs(5);
        assert_eq!(w.link_changed(later), vec![Effect::Warning(false)]);
        assert!(w.probe_due(later));
        assert_eq!(
            w.on_probe(later, Probe::Portal { login_url: "v".into() }),
            vec![Effect::OpenLoginWindow { url: "v".into() }],
            "the next network's portal opens its window again"
        );
    }

    #[test]
    fn bl2558_nm_connectivity_values_map() {
        assert_eq!(NmConnectivity::from_u32(2), NmConnectivity::Portal);
        assert_eq!(NmConnectivity::from_u32(4), NmConnectivity::Full);
        assert_eq!(NmConnectivity::from_u32(9), NmConnectivity::Unknown);
    }
}
