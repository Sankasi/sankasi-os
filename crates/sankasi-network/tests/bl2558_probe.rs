//! BL2558: the probe against a real HTTP server on the loopback.
use sankasi_network::connectivity::{probe, Probe};
use std::{
    io::{Read, Write},
    net::TcpListener,
    time::{Duration, Instant},
};

fn serve(response: &'static str) -> (String, std::thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/check", listener.local_addr().unwrap());
    let handle = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut buf = [0u8; 2048];
        let n = s.read(&mut buf).unwrap();
        s.write_all(response.as_bytes()).unwrap();
        String::from_utf8_lossy(&buf[..n]).to_string()
    });
    (url, handle)
}

#[test]
fn bl2558_a_204_is_online_and_the_request_is_a_plain_get_of_the_check_path() {
    let (url, server) = serve("HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
    assert_eq!(probe(&url, Duration::from_secs(2)), Probe::Online);
    let request = server.join().unwrap();
    assert!(request.starts_with("GET /check HTTP/1.1\r\n"), "{request}");
    assert!(request.contains("Host: 127.0.0.1:") || request.contains("Host: 127.0.0.1\r\n"));
}

#[test]
fn bl2558_a_redirect_is_a_portal_and_is_seen_within_two_seconds() {
    let (url, server) = serve("HTTP/1.1 302 Found\r\nLocation: http://login.example/start\r\nContent-Length: 0\r\n\r\n");
    let start = Instant::now();
    let result = probe(&url, Duration::from_secs(2));
    assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
    assert_eq!(result, Probe::Portal { login_url: "http://login.example/start".into() });
    server.join().unwrap();
}

#[test]
fn bl2558_a_200_page_in_place_of_204_is_a_portal_too() {
    let (url, server) = serve("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi");
    assert_eq!(probe(&url, Duration::from_secs(2)), Probe::Portal { login_url: url.clone() });
    server.join().unwrap();
}

#[test]
fn bl2558_nothing_listening_is_unreachable_and_an_unresolvable_name_is_a_dns_failure() {
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    assert_eq!(probe(&format!("http://127.0.0.1:{port}/check"), Duration::from_secs(1)), Probe::Unreachable);
    assert_eq!(probe("http://no-such-host.invalid/check", Duration::from_secs(2)), Probe::DnsFailure);
}
