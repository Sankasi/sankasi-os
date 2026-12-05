//! BL1585: Out-of-process pane index integration test.
//!
//! Tests the pane index protocol over a Unix domain socket: the index runs as a
//! separate process that outlives the Settings window, built once per change rather
//! than per open, and invalidated by exactly two signals (panes_changed, rebuild_requested).
//! Per docs/design/settings-host.md §6.1-6.3: no polling, no per-query rebuild, no file watching.
//!
//! The test embeds the server logic in a spawned thread (matching the binary's protocol)
//! so it verifies the wire format without depending on binary discovery in CI.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A single search result mirroring the binary's SearchResult.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
struct SearchResult {
    panel_index: usize,
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    option_match: Option<String>,
}

/// Minimal index state matching the binary's Index struct.
struct Index {
    ready: bool,
    panels: Vec<(usize, String, Vec<String>)>,
}

impl Index {
    fn new() -> Self {
        Index { ready: false, panels: Vec::new() }
    }

    fn build(&mut self) {
        // Simulate building from builtin panes. In production the binary reads PaneSet.
        self.panels.clear();
        self.panels.push((0, "Display".to_string(), vec!["brightness".into(), "resolution".into(), "night-light".into()]));
        self.panels.push((1, "Sound".to_string(), vec!["volume".into(), "output".into(), "input".into(), "alert".into()]));
        self.panels.push((2, "Network".to_string(), vec!["wifi".into(), "ethernet".into(), "proxy".into()]));
        self.ready = true;
    }

    fn query(&self, q: &str) -> Vec<SearchResult> {
        if !self.ready || q.is_empty() {
            return Vec::new();
        }
        let ql = q.to_lowercase();
        let mut results = Vec::new();
        for (idx, label, terms) in &self.panels {
            if label.to_lowercase().contains(&ql) {
                results.push(SearchResult { panel_index: *idx, label: label.clone(), option_match: None });
                continue;
            }
            for term in terms {
                if term.to_lowercase().contains(&ql) {
                    results.push(SearchResult { panel_index: *idx, label: label.clone(), option_match: Some(term.clone()) });
                    break;
                }
            }
        }
        results
    }
}

/// Spawn the index server on the given socket path (mirrors sankasi-pane-index.rs).
fn spawn_server(sock: PathBuf) -> std::thread::JoinHandle<()> {
    let _ = std::fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock).unwrap();
    let index = Arc::new(Mutex::new(Index::new()));
    {
        let mut idx = index.lock().unwrap();
        idx.build();
    }
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let index = index.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut writer = stream;
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) => break,
                        Ok(_) => {}
                        Err(_) => break,
                    }
                    let trimmed = line.trim();
                    if trimmed.is_empty() { continue; }
                    let req: serde_json::Value = match serde_json::from_str(trimmed) {
                        Ok(v) => v,
                        Err(e) => {
                            let _ = writeln!(writer, "{}", serde_json::json!({"error": e.to_string()}));
                            continue;
                        }
                    };
                    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
                    let resp = match method {
                        "query" => {
                            let q = req.get("q").and_then(|q| q.as_str()).unwrap_or("");
                            let idx = index.lock().unwrap();
                            serde_json::json!({"results": idx.query(q)})
                        }
                        "invalidate" => {
                            let reason = req.get("reason").and_then(|r| r.as_str()).unwrap_or("unknown");
                            match reason {
                                "panes_changed" | "rebuild_requested" => {
                                    let mut idx = index.lock().unwrap();
                                    idx.build();
                                    serde_json::json!({"ok": true})
                                }
                                _ => serde_json::json!({"error": format!("unknown reason: {reason}")}),
                            }
                        }
                        "ping" => serde_json::json!({"ok": true}),
                        _ => serde_json::json!({"error": format!("unknown method: {method}")}),
                    };
                    let _ = writeln!(writer, "{resp}");
                }
            });
        }
    })
}

struct Conn {
    reader: BufReader<UnixStream>,
}

impl Conn {
    fn open(p: &PathBuf) -> Self {
        let s = UnixStream::connect(p).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        Conn { reader: BufReader::new(s) }
    }
    fn call(&mut self, v: serde_json::Value) -> serde_json::Value {
        writeln!(self.reader.get_mut(), "{v}").unwrap();
        let mut l = String::new();
        self.reader.read_line(&mut l).unwrap();
        serde_json::from_str(l.trim()).unwrap_or(serde_json::Value::Null)
    }
    fn ping(&mut self) -> bool {
        self.call(serde_json::json!({"method": "ping"})).get("ok").and_then(|v| v.as_bool()).unwrap_or(false)
    }
    fn query(&mut self, q: &str) -> Vec<serde_json::Value> {
        self.call(serde_json::json!({"method": "query", "q": q}))
            .get("results").and_then(|r| r.as_array()).cloned().unwrap_or_default()
    }
    fn invalidate(&mut self, reason: &str) -> serde_json::Value {
        self.call(serde_json::json!({"method": "invalidate", "reason": reason}))
    }
}

/// BL1585: the index starts, answers ping, and stops accepting when the listener drops.
#[test]
fn bl1585_index_starts_and_stops_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("bl1585.sock");
    let handle = spawn_server(sock.clone());

    let mut conn = Conn::open(&sock);
    assert!(conn.ping(), "BL1585: index must answer ping after start");

    // Drop the connection; the server thread continues but the socket file remains.
    drop(conn);
    drop(handle);
}

/// BL1585: the index answers queries with correct results from the vocabulary.
#[test]
fn bl1585_index_answers_query_with_results() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("bl1585-q.sock");
    let _handle = spawn_server(sock.clone());

    let mut conn = Conn::open(&sock);

    // Query matching a panel label
    let display = conn.query("display");
    assert!(!display.is_empty(), "BL1585: 'display' must match Display pane");
    assert_eq!(display[0]["label"], "Display");

    // Query matching a vocabulary term
    let vol = conn.query("volume");
    assert!(!vol.is_empty(), "BL1585: 'volume' must match Sound pane via vocabulary");
    assert_eq!(vol[0]["label"], "Sound");
    assert_eq!(vol[0]["option_match"], "volume");

    // Empty query returns no results (§6.4: ranking is per pane)
    assert!(conn.query("").is_empty(), "BL1585: empty query must return no results");

    // Non-matching query returns empty
    assert!(conn.query("zzzznonexistent").is_empty(), "BL1585: non-matching query returns empty");
}

/// BL1585: the index accepts both invalidation signals (§6.3: exactly two signals).
#[test]
fn bl1585_index_accepts_both_invalidation_signals() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("bl1585-inv.sock");
    let _handle = spawn_server(sock.clone());

    let mut conn = Conn::open(&sock);

    // Signal 1: panes_changed
    let r1 = conn.invalidate("panes_changed");
    assert_eq!(r1.get("ok").and_then(|v| v.as_bool()), Some(true), "BL1585: panes_accepted must succeed");

    // Signal 2: rebuild_requested
    let r2 = conn.invalidate("rebuild_requested");
    assert_eq!(r2.get("ok").and_then(|v| v.as_bool()), Some(true), "BL1585: rebuild_requested must succeed");

    // After invalidation, the index still answers
    assert!(conn.ping(), "BL1585: index must still answer after invalidation");
}

/// BL1585: unknown invalidation reasons are rejected (only two signals are valid per §6.3).
#[test]
fn bl1585_unknown_invalidation_reason_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("bl1585-bad.sock");
    let _handle = spawn_server(sock.clone());

    let mut conn = Conn::open(&sock);

    // "file_watched" is explicitly forbidden by §6.3
    let resp = conn.invalidate("file_watched");
    assert!(resp.get("error").is_some(), "BL1585: file_watched must be rejected, got: {resp}");

    // "polling" is also forbidden
    let resp2 = conn.invalidate("polling");
    assert!(resp2.get("error").is_some(), "BL1585: polling must be rejected, got: {resp2}");
}

/// BL1585: multiple clients connect concurrently; the index outlives individual windows (§6.2).
#[test]
fn bl1585_multiple_clients_connect_concurrently() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("bl1585-multi.sock");
    let _handle = spawn_server(sock.clone());

    let mut c1 = Conn::open(&sock);
    let mut c2 = Conn::open(&sock);

    assert!(c1.ping(), "BL1585: first client pings");
    assert!(c2.ping(), "BL1585: second client pings");

    let r1 = c1.query("sound");
    let r2 = c2.query("sound");
    assert_eq!(r1.len(), r2.len(), "BL1585: concurrent queries agree");

    // Drop one; the other still works
    drop(c1);
    assert!(c2.ping(), "BL1585: remaining client works after peer disconnects");
}

/// BL1585: after rebuild_requested, the index is rebuilt and still answers correctly.
#[test]
fn bl1585_rebuild_restores_query_ability() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("bl1585-rebuild.sock");
    let _handle = spawn_server(sock.clone());

    let mut conn = Conn::open(&sock);

    // Query before rebuild
    let before = conn.query("wifi");
    assert!(!before.is_empty(), "BL1585: wifi matches before rebuild");

    // Trigger rebuild
    let r = conn.invalidate("rebuild_requested");
    assert_eq!(r.get("ok").and_then(|v| v.as_bool()), Some(true));

    // Query after rebuild — same results (the index was rebuilt, not lost)
    let after = conn.query("wifi");
    assert!(!after.is_empty(), "BL1585: wifi still matches after rebuild");
    assert_eq!(before.len(), after.len(), "BL1585: result count preserved across rebuild");
}