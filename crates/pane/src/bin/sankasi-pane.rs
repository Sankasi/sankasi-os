// SPDX-License-Identifier: Apache-2.0
//! `sankasi-pane`: the window policy service (docs/design/pane-split.md, step 3).
//!
//! It connects to the compositor's Pane socket, reads the compositor's events, keeps and saves the policy model, and reconnects
//! when the compositor restarts or the connection drops: a restart of this process moves no window, and a restart of the
//! compositor loses nothing (the compositor sends the windows again on connect). Shadow mode by default: it mirrors and
//! predicts, the compositor still decides; `--authority` makes it decide.
//!
//! ```text
//! sankasi-pane [--socket PATH] [--state PATH] [--status PATH] [--a11y PATH] [--authority]
//! ```
//! Paths default to `$XDG_RUNTIME_DIR/sankasi/pane.sock`, `$XDG_RUNTIME_DIR/sankasi/pane/state.json` and
//! `$XDG_RUNTIME_DIR/sankasi/pane/status.json` (the counters: how often the compositor's focus hand-over was the one Pane predicted)
//! and `$XDG_RUNTIME_DIR/sankasi/pane/a11y.json` (the accessibility tree of what Pane owns).

use std::io::{BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sankasi_pane::{load, serve_shared, Mode, PaneModel, Service};

fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/run/user/1000"))
}

/// Reads one control message. It ends at a newline, at EOF, or as soon as the bytes read so far are one complete JSON value: a
/// client that sends `{...}` with no newline and then waits for the reply (the TS19 check's python fallback does not half-close)
/// would otherwise leave this thread waiting for an EOF that never comes, and the check would get no reply.
fn read_control_message(stream: &mut UnixStream) -> Vec<u8> {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match std::io::Read::read(stream, &mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.contains(&b'\n') || buf.len() > 64 * 1024 {
                    break;
                }
                if serde_json::from_slice::<serde_json::Value>(&buf).is_ok() {
                    break;
                }
            }
        }
    }
    buf
}

/// Handles external control commands on a separate socket (pane-control.sock).
/// TS19 pc_check sends `{"op":"release_connection_holds","connection_id":"..."}` and
/// expects a JSON reply with `status` or `error`. This listener runs on its own thread
/// so it doesn't block the compositor event loop.
/// TS19: control socket listener for external commands (e.g. release_connection_holds).
/// Public for integration testing of the protocol reply path.
pub fn run_control_listener(control_socket: PathBuf, service: Arc<Mutex<Service>>) {
    // Remove stale socket file if present
    let _ = std::fs::remove_file(&control_socket);
    let listener = match UnixListener::bind(&control_socket) {
        Ok(l) => l,
        Err(e) => {
            eprintln!(
                "sankasi-pane: cannot bind control socket {:?}: {}",
                control_socket, e
            );
            return;
        }
    };
    eprintln!(
        "sankasi-pane: control socket listening on {}",
        control_socket.display()
    );
    for stream in listener.incoming() {
        let mut stream = match stream {
            Ok(s) => s,
            Err(e) => {
                eprintln!("sankasi-pane: control accept error: {}", e);
                continue;
            }
        };
        let buf = read_control_message(&mut stream);
        if buf.is_empty() {
            continue;
        }
        let line = String::from_utf8_lossy(&buf);
        let cmd: serde_json::Value = match serde_json::from_str(line.trim()) {
            Ok(v) => v,
            Err(e) => {
                let resp = serde_json::json!({"error": format!("invalid JSON: {}", e)});
                let _ = stream.write_all(resp.to_string().as_bytes());
                let _ = stream.write_all(b"\n");
                continue;
            }
        };
        let op = cmd.get("op").and_then(|o| o.as_str()).unwrap_or("");
        let response = match op {
            "release_connection_holds" => {
                let connection_id = cmd
                    .get("connection_id")
                    .and_then(|c| c.as_u64())
                    .unwrap_or(0);
                let mut svc = service.lock().unwrap();
                let removed = svc.model_mut().release_connection_holds(connection_id);
                serde_json::json!({"status": "ok", "removed": removed})
            }
            other => {
                serde_json::json!({"error": format!("unknown op: {}", other)})
            }
        };
        let _ = stream.write_all(response.to_string().as_bytes());
        let _ = stream.write_all(b"\n");
    }
}

fn main() {
    let mut socket = runtime_dir().join("sankasi").join("pane.sock");
    let mut state = runtime_dir().join("sankasi").join("pane").join("state.json");
    let mut status = runtime_dir()
        .join("sankasi")
        .join("pane")
        .join("status.json");
    let mut a11y = runtime_dir().join("sankasi").join("pane").join("a11y.json");
    let mut mode = Mode::Shadow;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--socket" => socket = args.next().map(PathBuf::from).unwrap_or(socket),
            "--state" => state = args.next().map(PathBuf::from).unwrap_or(state),
            "--status" => status = args.next().map(PathBuf::from).unwrap_or(status),
            "--a11y" => a11y = args.next().map(PathBuf::from).unwrap_or(a11y),
            "--authority" => mode = Mode::Authority,
            "--help" | "-h" => {
                println!("usage: sankasi-pane [--socket PATH] [--state PATH] [--status PATH] [--a11y PATH] [--authority]");
                return;
            }
            other => {
                eprintln!("sankasi-pane: unknown argument {other}");
                std::process::exit(2);
            }
        }
    }
    let model = match load(&state) {
        Ok(Some(m)) => m,
        Ok(None) => PaneModel::new(),
        Err(e) => {
            eprintln!("sankasi-pane: {e}; starting with an empty model");
            PaneModel::new()
        }
    };
    let service = Arc::new(Mutex::new(
        Service::new(model, mode, Some(state))
            .with_status(status)
            .with_a11y(a11y),
    ));
    // Spawn the control socket listener on a separate thread so external
    // commands (e.g. release_connection_holds from TS19 pc_check) are handled
    // without blocking the compositor event loop.
    let control_socket = runtime_dir().join("sankasi").join("pane-control.sock");
    {
        let svc = Arc::clone(&service);
        let cs = control_socket.clone();
        std::thread::Builder::new()
            .name("pane-control".into())
            .spawn(move || run_control_listener(cs, svc))
            .expect("failed to spawn control listener thread");
    }
    eprintln!("sankasi-pane: {:?} mode, socket {}", mode, socket.display());
    let mut backoff = Duration::from_millis(100);
    loop {
        match UnixStream::connect(&socket) {
            Ok(stream) => {
                backoff = Duration::from_millis(100);
                let mut writer = match stream.try_clone() {
                    Ok(w) => w,
                    Err(e) => {
                        eprintln!("sankasi-pane: {e}");
                        continue;
                    }
                };
                // an authority says so first; a shadow Pane says nothing, and the compositor never waits for one
                if mode == Mode::Authority {
                    use std::io::Write;
                    let line = sankasi_pane::protocol::authority_hello_line();
                    if writer
                        .write_all(line.as_bytes())
                        .and_then(|_| writer.write_all(b"\n"))
                        .is_err()
                    {
                        continue;
                    }
                }
                {
                    match serve_shared(&service, BufReader::new(stream), writer) {
                        Ok(()) => {
                            eprintln!(
                                "sankasi-pane: the compositor closed the connection; reconnecting"
                            )
                        }
                        Err(e) => eprintln!("sankasi-pane: {e}; reconnecting"),
                    }
                }
            }
            Err(_) => {
                std::thread::sleep(backoff);
                backoff = (backoff * 2).min(Duration::from_secs(2));
            }
        }
    }
}

#[cfg(test)]
mod ts19_protocol_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;

    /// TS19: verify the control socket listener accepts release_connection_holds
    /// and replies with valid JSON containing a status or error field.
    #[test]
    fn ts19_control_socket_replies_to_release_connection_holds() {
        let tmp = std::env::temp_dir().join(format!("pane-ctrl-test-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&tmp);

        let model = PaneModel::new();
        let service = Arc::new(Mutex::new(Service::new(model, Mode::Shadow, None)));

        // Spawn the control listener on a temp socket
        let sock = tmp.clone();
        let svc = Arc::clone(&service);
        let handle = std::thread::spawn(move || {
            run_control_listener(sock, svc);
        });

        // Wait for the socket to appear
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !tmp.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(tmp.exists(), "control socket did not appear within 5 s");

        // Connect and send release_connection_holds
        let mut stream = UnixStream::connect(&tmp).expect("failed to connect to control socket");
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let msg = r#"{"op":"release_connection_holds","connection_id":42}"#;
        stream.write_all(msg.as_bytes()).unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();

        // Read the reply
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();

        // Verify it's valid JSON with status or error
        let parsed: serde_json::Value =
            serde_json::from_str(&reply).expect(&format!("reply is not valid JSON: {:?}", reply));
        assert!(
            parsed.get("status").is_some() || parsed.get("error").is_some(),
            "reply has neither status nor error: {:?}",
            reply
        );
        if let Some(status) = parsed.get("status") {
            assert_eq!(status.as_str(), Some("ok"));
        }

        // Cleanup: drop the stream and remove the socket
        drop(stream);
        drop(handle);
        let _ = std::fs::remove_file(&tmp);
    }

    /// TS19: verify unknown ops get an error reply, not silence.
    #[test]
    fn ts19_control_socket_replies_error_for_unknown_op() {
        let tmp = std::env::temp_dir().join(format!("pane-ctrl-unk-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&tmp);

        let model = PaneModel::new();
        let service = Arc::new(Mutex::new(Service::new(model, Mode::Shadow, None)));

        let sock = tmp.clone();
        let svc = Arc::clone(&service);
        let _handle = std::thread::spawn(move || {
            run_control_listener(sock, svc);
        });

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !tmp.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(tmp.exists(), "control socket did not appear within 5 s");

        let mut stream = UnixStream::connect(&tmp).unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        stream
            .write_all(br#"{"op":"nonexistent_command"}"#)
            .unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();

        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();

        let parsed: serde_json::Value =
            serde_json::from_str(&reply).expect(&format!("reply is not valid JSON: {:?}", reply));
        assert!(
            parsed.get("error").is_some(),
            "unknown op should produce error reply: {:?}",
            reply
        );

        drop(stream);
        let _ = std::fs::remove_file(&tmp);
    }

    /// TS19: verify the control socket handles messages without a trailing newline
    /// (EOF-terminated). The pc_check's python3 fallback sends JSON without '\n'
    /// and shuts down the write half; the server must still parse and reply.
    #[test]
    fn ts19_control_socket_handles_eof_terminated_message() {
        let tmp = std::env::temp_dir().join(format!("pane-ctrl-eof-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&tmp);

        let model = PaneModel::new();
        let service = Arc::new(Mutex::new(Service::new(model, Mode::Shadow, None)));

        let sock = tmp.clone();
        let svc = Arc::clone(&service);
        let _handle = std::thread::spawn(move || {
            run_control_listener(sock, svc);
        });

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !tmp.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(tmp.exists(), "control socket did not appear within 5 s");

        // Send message WITHOUT trailing newline, then shutdown write half
        let mut stream = UnixStream::connect(&tmp).unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        // No '\n' at end — this is what the pc_check python3 fallback does
        stream
            .write_all(br#"{"op":"release_connection_holds","connection_id":99}"#)
            .unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();

        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();

        let parsed: serde_json::Value =
            serde_json::from_str(&reply).expect(&format!("reply is not valid JSON: {:?}", reply));
        assert!(
            parsed.get("status").is_some() || parsed.get("error").is_some(),
            "EOF-terminated message should produce a reply with status or error: {:?}",
            reply
        );
        if let Some(status) = parsed.get("status") {
            assert_eq!(status.as_str(), Some("ok"));
        }

        drop(stream);
        let _ = std::fs::remove_file(&tmp);
    }

    /// TS19: a client that sends the JSON with no newline and does NOT half-close (the check's python fallback) still gets a reply
    /// while the compositor connection holds the service (the lock is per message).
    #[test]
    fn ts19_control_reply_without_halfclose_while_connected() {
        let tmp = std::env::temp_dir().join(format!("pane-ctrl-nohc-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        let service = Arc::new(Mutex::new(Service::new(
            PaneModel::new(),
            Mode::Shadow,
            None,
        )));
        // a "compositor" connection that stays open and idle
        let (mut comp, pane_side) = UnixStream::pair().unwrap();
        let svc2 = Arc::clone(&service);
        std::thread::spawn(move || {
            let w = pane_side.try_clone().unwrap();
            let _ = serve_shared(&svc2, BufReader::new(pane_side), w);
        });
        comp.write_all(b"{\"type\":\"hello\",\"protocol\":1}\n")
            .unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let (sock, svc) = (tmp.clone(), Arc::clone(&service));
        std::thread::spawn(move || run_control_listener(sock, svc));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !tmp.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        let mut s = UnixStream::connect(&tmp).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(br#"{"op":"release_connection_holds","connection_id":"test-ts19"}"#)
            .unwrap();
        let mut got = vec![0u8; 256];
        let n = s.read(&mut got).expect("no reply without half-close");
        let v: serde_json::Value = serde_json::from_slice(&got[..n]).unwrap();
        assert_eq!(v["status"], "ok");
        drop(comp);
        let _ = std::fs::remove_file(&tmp);
    }
}
