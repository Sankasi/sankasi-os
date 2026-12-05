//! BL2569: offline apps get EHOSTUNREACH at once instead of a timeout.
//!
//! A default route of type `unreachable` with a very high metric is installed once. While any real default route exists it is never
//! chosen; when the last link goes away it is the only match, and the kernel answers every connect with EHOSTUNREACH immediately.
use std::{io, process::Command};

/// Higher than any metric NetworkManager gives a real default route (it uses 100 to 20600 or so; 32766 is the last usable one).
pub const METRIC: &str = "32000";

/// The `ip` argument lists that install the route for IPv4 and IPv6.
pub fn ip_arguments() -> [Vec<&'static str>; 2] {
    [
        vec!["-4", "route", "replace", "unreachable", "default", "metric", METRIC],
        vec!["-6", "route", "replace", "unreachable", "default", "metric", METRIC],
    ]
}

/// Runs `ip` (from `PATH`) for each family. IPv6 may be disabled on the host: it succeeds when either family took the route.
pub fn install() -> io::Result<()> {
    let mut results = ip_arguments().into_iter().map(|args| {
        let out = Command::new("ip").args(&args).output()?;
        if out.status.success() {
            Ok(())
        } else {
            Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_string()))
        }
    });
    let v4 = results.next().unwrap();
    let v6 = results.next().unwrap();
    v4.or(v6)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bl2569_the_route_is_unreachable_default_with_a_metric_above_real_routes() {
        let [v4, v6] = ip_arguments();
        for a in [&v4, &v6] {
            assert!(a.windows(2).any(|w| w == ["unreachable", "default"]));
            assert!(a.contains(&"replace"), "installing twice must not fail");
        }
        assert_eq!(v4[0], "-4");
        assert_eq!(v6[0], "-6");
        assert!(METRIC.parse::<u32>().unwrap() > 20600);
    }
}
