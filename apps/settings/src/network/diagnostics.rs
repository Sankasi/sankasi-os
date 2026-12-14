//! BL4958: one-click network diagnostic covering link, local network, DNS and internet.
//!
//! The model ([`Check`], [`Step`], [`Report`]) is pure given probe answers, so tests drive it without a
//! network. The real probes are thin: sysfs carrier for the link, a ping of the default gateway for the
//! local network, a resolution of a well-known name for DNS and the connectivity probe for the internet.

/// The four steps of the diagnostic, in the order they run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// A network interface has a carrier (cable in, Wi-Fi associated).
    Link,
    /// The default gateway (or any local address) answers.
    LocalNetwork,
    /// A host name resolves.
    Dns,
    /// The internet probe answers.
    Internet,
}

impl Step {
    pub const ALL: [Step; 4] = [Step::Link, Step::LocalNetwork, Step::Dns, Step::Internet];
    pub fn label(self) -> &'static str {
        match self {
            Self::Link => "Network link",
            Self::LocalNetwork => "Local network",
            Self::Dns => "Domain names",
            Self::Internet => "Internet",
        }
    }
    /// The one-line advice when the step is the first to fail.
    pub fn advice(self, wired: bool) -> &'static str {
        match self {
            Self::Link => if wired { "Check the cable is plugged in" } else { "Check Wi-Fi is on and you are connected" },
            Self::LocalNetwork => "Restart your router, then try again",
            Self::Dns => "The network's name server may be down. Try another network",
            Self::Internet => "The connection reaches the router but not the internet",
        }
    }
}

/// The outcome of one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Check {
    #[default]
    /// The step has not run yet (the diagnostic stops at the first failure).
    Skipped,
    Pass,
    Fail,
}

/// One-click diagnostic result: every step marked, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Report {
    pub link: Check,
    pub local: Check,
    pub dns: Check,
    pub internet: Check,
}

impl Report {
    pub fn check(self, step: Step) -> Check {
        match step {
            Step::Link => self.link,
            Step::LocalNetwork => self.local,
            Step::Dns => self.dns,
            Step::Internet => self.internet,
        }
    }
    /// The first failing step, in run order; `None` when everything passed.
    pub fn first_failure(self) -> Option<Step> {
        Step::ALL.into_iter().find(|&s| self.check(s) == Check::Fail)
    }
    /// The headline: "All good" or the first failure's advice.
    pub fn summary(self, wired: bool) -> String {
        match self.first_failure() {
            None => "All checks passed".into(),
            Some(step) => {
                let skipped: Vec<&str> = Step::ALL
                    .iter()
                    .skip_while(|&s| *s != step)
                    .skip(1)
                    .filter(|&s| self.check(*s) == Check::Skipped)
                    .map(|s| s.label())
                    .collect();
                let mut line = String::new();
                if (self.check(step) == Check::Fail && self.check(Step::Link) == Check::Pass && step != Step::Link) || step == Step::Link {
                    line.push_str(step.advice(wired));
                }
                if !skipped.is_empty() {
                    line.push_str(&format!(" ({} not tested)", skipped.join(", ")));
                }
                line
            }
        }
    }
}

/// Build the report from the four probe answers, in run order. A failure leaves the later steps `Skipped`.
pub fn derive(link: bool, local: Option<bool>, dns: Option<bool>, internet: Option<bool>) -> Report {
    let mut r = Report { link: if link { Check::Pass } else { Check::Fail }, ..Default::default() };
    if !link {
        r.local = Check::Skipped;
        r.dns = Check::Skipped;
        r.internet = Check::Skipped;
        return r;
    }
    // A skipped step (the probe could not be asked) lets later steps still run;
    // only a failure stops the chain.
    r.local = local.map_or(Check::Skipped, |ok| if ok { Check::Pass } else { Check::Fail });
    if r.local == Check::Fail {
        r.dns = Check::Skipped;
        r.internet = Check::Skipped;
        return r;
    }
    r.dns = dns.map_or(Check::Skipped, |ok| if ok { Check::Pass } else { Check::Fail });
    if r.dns == Check::Fail {
        r.internet = Check::Skipped;
        return r;
    }
    r.internet = internet.map_or(Check::Skipped, |ok| if ok { Check::Pass } else { Check::Fail });
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl4958_all_pass() {
        let r = derive(true, Some(true), Some(true), Some(true));
        assert_eq!(r.first_failure(), None);
        assert_eq!(r.summary(false), "All checks passed");
        for s in Step::ALL {
            assert_eq!(r.check(s), Check::Pass);
        }
    }

    #[test]
    fn bl4958_link_failure_skips_the_rest() {
        let r = derive(false, Some(true), Some(true), Some(true));
        assert_eq!(r.link, Check::Fail);
        assert_eq!(r.first_failure(), Some(Step::Link));
        assert_eq!(r.local, Check::Skipped);
        assert_eq!(r.dns, Check::Skipped);
        assert_eq!(r.internet, Check::Skipped);
        assert!(r.summary(true).contains("cable"), "{}", r.summary(true));
    }

    #[test]
    fn bl4958_local_failure_skips_dns_and_internet() {
        let r = derive(true, Some(false), Some(true), Some(true));
        assert_eq!(r.first_failure(), Some(Step::LocalNetwork));
        assert_eq!(r.dns, Check::Skipped);
        assert_eq!(r.internet, Check::Skipped);
        assert!(r.summary(false).contains("router"), "{}", r.summary(false));
    }

    #[test]
    fn bl4958_dns_failure_skips_internet() {
        let r = derive(true, Some(true), Some(false), Some(true));
        assert_eq!(r.first_failure(), Some(Step::Dns));
        assert_eq!(r.internet, Check::Skipped);
        assert!(r.summary(false).contains("name server"), "{}", r.summary(false));
    }

    #[test]
    fn bl4958_internet_only_failure_tells_the_router_reached() {
        let r = derive(true, Some(true), Some(true), Some(false));
        assert_eq!(r.first_failure(), Some(Step::Internet));
        assert!(r.summary(false).contains("reaches the router"), "{}", r.summary(false));
    }

    #[test]
    fn bl4958_unavailable_probe_is_skipped_not_failed() {
        // No gateway known (None): the step is skipped, later steps still run.
        let r = derive(true, None, Some(true), Some(false));
        assert_eq!(r.local, Check::Skipped);
        assert_eq!(r.dns, Check::Pass);
        assert_eq!(r.first_failure(), Some(Step::Internet));
    }
}

// ---------------------------------------------------------------------------
// Real probes: thin, each answering Option<bool> (None = could not ask).
// Pure model above; these touch the system and are injectable for tests.
// ---------------------------------------------------------------------------

/// Carrier of the named interface from sysfs: `1` means a link (cable in, Wi-Fi associated).
pub fn probe_link_iface(root: &std::path::Path, iface: &str) -> Option<bool> {
    std::fs::read_to_string(root.join("class/net").join(iface).join("carrier"))
        .ok()
        .map(|t| t.trim() == "1")
}

/// The default gateway IPv4 from /proc/net/route (the lowest-metric default route), if any.
pub fn default_gateway(route_file: &str) -> Option<std::net::Ipv4Addr> {
    let file = std::fs::read_to_string(route_file).ok()?;
    for line in file.lines().skip(1) {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 3 && f[1] == "00000000" {
            let hex = f[2];
            if hex.len() != 8 { continue; }
            let b: [u8; 4] = (0..4)
                .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0))
                .collect::<Vec<_>>()
                .try_into()
                .ok()?;
            // /proc/net/route stores the address little-endian.
            return Some(std::net::Ipv4Addr::new(b[3], b[2], b[1], b[0]));
        }
    }
    None
}

fn tcp_probe(host: &str, port: u16) -> Option<bool> {
    use std::net::TcpStream;
    use std::time::Duration;
    let addr = format!("{host}:{port}");
    let timeout = Duration::from_millis(1500);
    // Resolve first so a DNS failure is distinguishable from a connect failure.
    use std::net::ToSocketAddrs;
    let addrs: Vec<_> = addr.to_socket_addrs().ok()?.collect();
    if addrs.is_empty() { return Some(false); }
    for a in addrs {
        if TcpStream::connect_timeout(&a, timeout).is_ok() { return Some(true); }
    }
    Some(false)
}

/// The answer of one probe, given the snapshot's own answers where it knows better.
/// `link` comes from the carrier of the active interface; `local` from the gateway;
/// `dns` resolves a well-known name; `internet` connects to the connectivity probe.
pub fn run_probes(link: Option<bool>, dns_host: &str, internet_host: &str) -> (Option<bool>, Option<bool>, Option<bool>, Option<bool>) {
    let local = default_gateway("/proc/net/route").map(|gw| {
        // A gateway rarely answers on TCP port 1, but a refused connection still
        // proves the host is up: the packet reached it and came back.
        use std::net::TcpStream;
        use std::time::Duration;
        let addr = std::net::SocketAddr::from((gw, 1));
        match TcpStream::connect_timeout(&addr, Duration::from_millis(1500)) {
            Ok(_) => true,
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => true,
            _ => false,
        }
    });
    let dns = dns_ok(dns_host);
    let internet = tcp_probe(internet_host, 80);
    (link, local, dns, internet)
}

/// DNS probe: resolve a well-known name. Resolving through TcpStream's
/// `to_socket_addrs` conflates DNS with connectivity, so resolve the name
/// on its own; None means the resolver could not be asked.
fn dns_ok(host: &str) -> Option<bool> {
    use std::net::ToSocketAddrs;
    (host, 0).to_socket_addrs().map(|mut it| it.next().is_some()).ok()
}


// ---------------------------------------------------------------------------
// Pane state: the last report and the airplane-mode row model.
// ---------------------------------------------------------------------------

use std::cell::RefCell;

thread_local! {
    static LAST: RefCell<Option<Report>> = const { RefCell::new(None) };
    static RUNNING: RefCell<bool> = const { RefCell::new(false) };
    /// BL9576: when the current run started, for timeout detection.
    static RUN_STARTED: RefCell<Option<std::time::Instant>> = const { RefCell::new(None) };
}

/// The report of the last completed run, if any.
pub fn last() -> Option<Report> { LAST.with(|l| *l.borrow()) }
/// BL5080: tests pin the report the pane reads (None clears it).
#[cfg(test)]
pub fn set_test_report(r: Option<Report>) { LAST.with(|l| *l.borrow_mut() = r); }
/// True while the probes are in flight.
pub fn is_running() -> bool { RUNNING.with(|r| *r.borrow()) }

/// BL9576: elapsed milliseconds since the current run started, or None if not running.
pub fn run_elapsed_ms() -> Option<u64> {
    RUN_STARTED.with(|t| t.borrow().map(|i| i.elapsed().as_millis() as u64))
}

/// BL9576: whether the current run has exceeded the 10 s timeout.
pub fn is_timed_out() -> bool {
    run_elapsed_ms().map_or(false, |ms| ms >= 10_000)
}

/// Start a run in a background thread (probes take up to a few seconds).
/// A run already in flight is not restarted.
pub fn start() {
    if RUNNING.with(|r| *r.borrow()) { return; }
    RUNNING.with(|r| *r.borrow_mut() = true);
    // BL9576: record start time for timeout detection; label changes to "Checking…" within 100 ms.
    RUN_STARTED.with(|t| *t.borrow_mut() = Some(std::time::Instant::now()));
    let wired = super::pane_snapshot().status.wired_connected;
    let ssid = super::pane_snapshot().status.connected_ssid.clone();
    std::thread::spawn(move || {
        let sys = std::path::Path::new("/sys");
        let link = if wired {
            super::pane_snapshot().status.wired_interface.as_deref().and_then(|i| probe_link_iface(sys, i))
        } else if ssid.is_some() {
            wireless_iface().and_then(|i| probe_link_iface(sys, &i))
        } else {
            Some(false)
        };
        let (l, lo, d, i) = run_probes(link, "example.org", "1.1.1.1");
        LAST.with(|slot| *slot.borrow_mut() = Some(derive(l.unwrap_or(false), lo, d, i)));
        RUNNING.with(|r| *r.borrow_mut() = false);
        // BL9576: clear start time when run completes (success or natural end).
        RUN_STARTED.with(|t| *t.borrow_mut() = None);
    });
}

/// The first interface under /sys/class/net with a `wireless` directory.
fn wireless_iface() -> Option<String> {
    let mut it = std::fs::read_dir("/sys/class/net").ok()?.flatten();
    it.find(|e| e.path().join("wireless").is_dir()).map(|e| e.file_name().to_string_lossy().into_owned())
}

/// The addresses the Copy action puts on the clipboard: Wi-Fi and wired, one per line.
/// BL5080: the captive-portal sign-in page the degraded state card opens:
/// the same well-known connectivity probe target the checks use, so the
/// page shown is the network's own sign-in redirect.
pub fn portal_url() -> String {
    "http://connectivity-check.ubuntu.com/".to_string()
}

pub fn addresses_text() -> String {
    let st = super::pane_snapshot().status;
    let mut lines = Vec::new();
    if let Some(ip) = st.ip_address { lines.push(format!("Wi-Fi IP: {ip}")); }
    if let Some(ip) = st.wired_ip { lines.push(format!("Wired IP: {ip}")); }
    if let Some(gw) = default_gateway("/proc/net/route") { lines.push(format!("Gateway: {gw}")); }
    if lines.is_empty() { "No addresses".into() } else { lines.join("\n") }
}

/// BL4958: airplane-mode row model — which radios exist, whether the mode is
/// on, and whether anything here is controllable (a present radio that a hard
/// switch does not lock).
pub mod airplane_mode {
    use sankasi_network::airplane::{Airplane, Radio, RadioState, RfkillDevice};

    fn states() -> Vec<(Radio, RadioState)> {
        use sankasi_network::airplane::RadioBackend as _;
        let mut b = RfkillDevice::system();
        Radio::ALL.iter().filter_map(|&r| b.state(r).ok().map(|s| (r, s))).collect()
    }

    /// Any radio present and not hard-blocked: software can act on it.
    pub fn controllable() -> bool {
        states().iter().any(|(_, s)| s.present && !s.hard_blocked)
    }

    pub fn is_on() -> bool { Airplane::system().is_on() }

    /// The explanation of what the toggle affects: the radios this machine has.
    /// BL9660 (settings/network-state): when Airplane mode is on but a radio
    /// has been re-enabled (not soft-blocked), explicitly indicate the exception
    /// so the user understands why Wi-Fi works despite Airplane mode being on.
    pub fn explanation() -> String {
        let sts = states();
        let on = is_on();
        let names: Vec<&str> = sts.iter().filter(|(_, s)| s.present).map(|(r, _)| match r {
            Radio::Wifi => "Wi-Fi",
            Radio::Bluetooth => "Bluetooth",
            Radio::Cellular => "cellular",
        }).collect();
        if names.is_empty() { return "No radios on this machine".into(); }
        // BL9660: detect radios that are present but NOT soft-blocked while
        // Airplane mode is on — these have been re-enabled and work despite
        // the toggle showing "on". List them as exceptions.
        if on {
            let exceptions: Vec<&str> = sts.iter()
                .filter(|(_, s)| s.present && !s.soft_blocked)
                .map(|(r, _)| match r {
                    Radio::Wifi => "Wi-Fi",
                    Radio::Bluetooth => "Bluetooth",
                    Radio::Cellular => "cellular",
                })
                .collect();
            if !exceptions.is_empty() {
                return format!(
                    "Turns off {}. {} re-enabled during Airplane mode.",
                    names.join(", "),
                    exceptions.join(", ")
                );
            }
        }
        format!("Turns off {}", names.join(", "))
    }

    /// Flip airplane mode. Errors when nothing is controllable.
    pub fn toggle() -> Result<bool, String> {
        if !controllable() { return Err("No controllable radios".into()); }
        let on = is_on();
        
        let mut b = RfkillDevice::system();
        let air = Airplane::system();
        let r = if on { air.disable(&mut b) } else { air.enable(&mut b) };
        r.map(|_| !on).map_err(|e| match e { sankasi_network::airplane::Error::Io(io) => io.to_string(), sankasi_network::airplane::Error::Timeout => "The radios did not respond in time".into() })
    }
}
