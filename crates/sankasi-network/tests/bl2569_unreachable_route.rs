//! BL2569: with the `unreachable` default route installed and no real route, a connect fails at once with EHOSTUNREACH.
//! Runs in a private user and network namespace (`unshare -rn`), so it touches no real routing table.
use std::{
    io::ErrorKind,
    net::{SocketAddr, TcpStream},
    process::Command,
    time::{Duration, Instant},
};

const CHILD: &str = "BL2569_CHILD";
const EHOSTUNREACH: i32 = 113;
const ENETUNREACH: i32 = 101;

fn connect_errno() -> (i32, Duration) {
    let start = Instant::now();
    let addr: SocketAddr = "192.0.2.1:80".parse().unwrap();
    let e = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).unwrap_err();
    assert_ne!(e.kind(), ErrorKind::TimedOut, "an offline connect must not wait for a timeout");
    (e.raw_os_error().unwrap_or(-1), start.elapsed())
}

#[test]
fn bl2569_offline_connects_fail_at_once_with_ehostunreach_not_a_timeout() {
    match std::env::var(CHILD).as_deref() {
        Ok("without") => {
            assert!(Command::new("ip").args(["link", "set", "lo", "up"]).status().unwrap().success());
            let (errno, _) = connect_errno();
            assert_eq!(errno, ENETUNREACH, "without the route the kernel says network unreachable");
            return;
        }
        Ok("with") => {
            assert!(Command::new("ip").args(["link", "set", "lo", "up"]).status().unwrap().success());
            sankasi_network::route::install().expect("the route installs in the namespace");
            let (errno, took) = connect_errno();
            assert_eq!(errno, EHOSTUNREACH);
            assert!(took < Duration::from_millis(500), "{took:?}");
            return;
        }
        _ => {}
    }
    for mode in ["without", "with"] {
        let status = Command::new("unshare")
            .args(["-rn"])
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", "bl2569_offline_connects_fail_at_once_with_ehostunreach_not_a_timeout", "--test-threads=1", "--nocapture"])
            .env(CHILD, mode)
            .status()
            .expect("unshare must be available");
        assert!(status.success(), "the {mode} child failed");
    }
}
