//! BL1590: Privacy & Security lists what apps were granted and the per-item approvals, and reverses one through the broker.
//! The pane talks to a stand-in broker on a real Unix socket speaking the Permission Broker's host-door protocol
//! (the broker's own behaviour is proven in crates/permissions/tests/review_bl1590.rs).
use crate::consent_review as cr;
use crate::panels::hits::{self, Act};
use crate::pane_clicks::{click, open, redraw};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};

struct FakeBroker {
    store: Arc<Mutex<Vec<Value>>>,
    _dir: tempfile::TempDir,
}

fn row(what: &str, how: Value) -> Value {
    json!({"signer": "dev", "app_id": "notes", "name": "Notes", "what": what, "allow": true, "how_long": how})
}

fn broker(rows: Vec<Value>) -> FakeBroker {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("permissions.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let store = Arc::new(Mutex::new(rows));
    let s = store.clone();
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&conn).read_line(&mut line).unwrap();
            let v: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
            let mut store = s.lock().unwrap();
            let r = match v["method"].as_str() {
                Some("review") => {
                    let per = |r: &&Value| r["what"].as_str().unwrap().starts_with("files.h");
                    json!({"ok": true,
                           "grants": store.iter().filter(|r| !per(r)).cloned().collect::<Vec<_>>(),
                           "overrides": store.iter().filter(per).cloned().collect::<Vec<_>>()})
                }
                Some("revoke") => {
                    store.retain(|r| r["what"] != v["what"] || r["app_id"] != v["app_id"]);
                    json!({"ok": true})
                }
                _ => json!({"ok": false, "error": "unknown method"}),
            };
            let mut w = &conn;
            let _ = writeln!(w, "{r}");
        }
    });
    crate::tenv::set_var("SANKASI_PERMISSIONS_SOCKET", &path);
    FakeBroker { store, _dir: dir }
}

#[test]
fn bl1590_privacy_pane_lists_grants_and_overrides_and_reverses_one_through_the_broker() {
    let b = broker(vec![
        row("files.read", json!({"kind": "session", "session": "s1"})),
        row("files.habc.read", json!({"kind": "until_revoked"})),
        row("files.hdef.read", json!({"kind": "once"})),
    ]);
    // opening the pane reads the broker: both lists, with the override rows' Reverse controls registered
    let mut s = open("Privacy & Security");
    let r = cr::current();
    assert_eq!(r.grants.len(), 1, "{r:?}");
    assert_eq!(r.overrides.len(), 2, "{r:?}");
    assert_eq!(r.grants[0].capability_words(), "Read your files");
    assert_eq!(r.grants[0].how_long_words(), "until you sign out");
    assert_eq!(r.overrides[0].capability_words(), "Open one chosen item");
    assert!(hits::centre_of(&Act::ReverseOverride(0)).is_some(), "first override has a Reverse control");
    assert!(hits::centre_of(&Act::ReverseOverride(1)).is_some(), "second override has a Reverse control");
    assert!(hits::centre_of(&Act::ReverseOverride(2)).is_none());

    // clicking Reverse asks the broker, whose store loses exactly that approval
    assert!(click(&mut s, &Act::ReverseOverride(0)));
    let kept: Vec<String> = b.store.lock().unwrap().iter().map(|r| r["what"].as_str().unwrap().to_string()).collect();
    assert_eq!(kept, ["files.read", "files.hdef.read"]);
    redraw(&s);
    assert_eq!(cr::current().overrides.len(), 1, "the pane re-reads after a reversal");
    assert!(hits::centre_of(&Act::ReverseOverride(1)).is_none(), "the reversed row is gone from the pane");
    crate::tenv::remove_var("SANKASI_PERMISSIONS_SOCKET");
}

#[test]
fn bl1590_an_unreachable_broker_says_so_instead_of_an_empty_list() {
    crate::tenv::set_var("SANKASI_PERMISSIONS_SOCKET", "/nonexistent/permissions.sock");
    let _s = open("Privacy & Security");
    let r = cr::current();
    assert!(r.grants.is_empty() && r.overrides.is_empty());
    assert!(r.unavailable.as_deref().is_some_and(|e| e.contains("not reachable")), "{r:?}");
    assert!(cr::reverse(0).is_err(), "nothing to reverse");
    crate::tenv::remove_var("SANKASI_PERMISSIONS_SOCKET");
}
