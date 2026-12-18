//! The permission broker's answer for camera.read (docs: crates/permissions): `ask` over its socket, one request per connection. Fails closed: a
//! broker that cannot be reached is a denial.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub const DEFAULT_SOCKET: &str = "/run/sankasi/permissions.sock";
pub const APP_ID: &str = "sankasi-camera";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Allowed,
    Denied,
    BrokerUnavailable,
}

pub fn socket_path() -> std::path::PathBuf {
    std::env::var_os("SANKASI_PERMISSIONS_SOCKET").map(Into::into).unwrap_or_else(|| DEFAULT_SOCKET.into())
}

/// The request line for the camera.
pub fn request(session: &str) -> String {
    serde_json::json!({"method": "ask", "signer": "platform", "app_id": APP_ID, "what": sankasi_camera::CAMERA_PERMISSION, "session": session}).to_string()
}

/// Read the answer out of the broker's reply line.
pub fn parse_answer(line: &str) -> Answer {
    match serde_json::from_str::<serde_json::Value>(line) {
        Ok(v) if v["ok"] == true && v["state"] == "allowed" => Answer::Allowed,
        _ => Answer::Denied,
    }
}

/// Ask the broker at `socket`. The first use may show the system's permission prompt, so the wait is long.
pub fn ask_at(socket: &std::path::Path, session: &str) -> Answer {
    let Ok(mut s) = UnixStream::connect(socket) else { return Answer::BrokerUnavailable };
    let _ = s.set_read_timeout(Some(Duration::from_secs(120)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(3)));
    if writeln!(s, "{}", request(session)).is_err() {
        return Answer::BrokerUnavailable;
    }
    let mut line = String::new();
    if BufReader::new(s).read_line(&mut line).is_err() {
        return Answer::BrokerUnavailable;
    }
    parse_answer(&line)
}

/// The request line for another object (the microphone for a recording's sound).
pub fn request_what(what: &str, session: &str) -> String {
    serde_json::json!({"method": "ask", "signer": "platform", "app_id": APP_ID, "what": what, "session": session}).to_string()
}

pub fn ask_microphone() -> Answer {
    ask_what_at(&socket_path(), MICROPHONE_PERMISSION, &format!("camera-mic-{}", std::process::id()))
}

pub const MICROPHONE_PERMISSION: &str = "microphone.read";

pub fn ask_what_at(socket: &std::path::Path, what: &str, session: &str) -> Answer {
    let Ok(mut s) = UnixStream::connect(socket) else { return Answer::BrokerUnavailable };
    let _ = s.set_read_timeout(Some(Duration::from_secs(120)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(3)));
    if writeln!(s, "{}", request_what(what, session)).is_err() {
        return Answer::Denied;
    }
    let mut line = String::new();
    if BufReader::new(s).read_line(&mut line).is_err() {
        return Answer::Denied;
    }
    parse_answer(&line)
}

pub fn ask() -> Answer {
    ask_at(&socket_path(), &format!("camera-{}", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_names_the_app_and_camera_read_and_only_allowed_opens_the_camera() {
        let v: serde_json::Value = serde_json::from_str(&request("s1")).unwrap();
        assert_eq!((v["method"].as_str(), v["app_id"].as_str(), v["what"].as_str(), v["session"].as_str()), (Some("ask"), Some("sankasi-camera"), Some("camera.read"), Some("s1")));
        assert_eq!(parse_answer(r#"{"ok":true,"state":"allowed"}"#), Answer::Allowed);
        for bad in [r#"{"ok":true,"state":"denied"}"#, r#"{"ok":true,"state":"unset"}"#, r#"{"ok":false,"error":"x"}"#, "garbage", ""] {
            assert_eq!(parse_answer(bad), Answer::Denied, "{bad}");
        }
    }

    #[test]
    fn a_broker_that_answers_on_its_socket_is_asked_and_a_missing_one_is_a_denial() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("p.sock");
        assert_eq!(ask_at(&path, "s"), Answer::BrokerUnavailable, "no broker: closed");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let t = std::thread::spawn(move || {
            for reply in [r#"{"ok":true,"state":"allowed"}"#, r#"{"ok":true,"state":"denied"}"#] {
                let (mut c, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(c.try_clone().unwrap()).read_line(&mut line).unwrap();
                assert!(line.contains("camera.read") && line.contains("sankasi-camera"));
                writeln!(c, "{reply}").unwrap();
            }
        });
        assert_eq!(ask_at(&path, "s"), Answer::Allowed);
        assert_eq!(ask_at(&path, "s"), Answer::Denied);
        t.join().unwrap();
    }
}
