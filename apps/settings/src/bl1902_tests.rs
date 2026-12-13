//! BL1902 (settings-host.md 9.1): the capability list shows what a component was granted and, apart, what it used in the last 30 days.
//! A stand-in Permission Broker on a real Unix socket holds camera and location grants and a usage log with location only.
use crate::consent_review as cr;
use crate::panels::{TEXT_LOG};
use crate::pane_clicks::open;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;

const NOW: i64 = 1_764_460_800; // 2025-11-30 00:00 UTC
const TEN_DAYS_AGO: i64 = NOW - 10 * 86_400;

fn grant(what: &str) -> Value {
    json!({"signer": "dev", "app_id": "cam", "name": "Camera app", "what": what, "allow": true, "how_long": {"kind": "until_revoked"}})
}

fn serve(grants: Vec<Value>, usage: Vec<Value>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("permissions.sock");
    let listener = UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&conn).read_line(&mut line).unwrap();
            let r = json!({"ok": true, "grants": grants, "overrides": [], "usage": usage});
            let mut w = &conn;
            let _ = writeln!(w, "{r}");
        }
    });
    crate::tenv::set_var("SANKASI_PERMISSIONS_SOCKET", &path);
    dir
}

#[test]
fn bl1902_the_capability_list_shows_granted_and_used_apart_with_an_unused_grant_visible() {
    let _dir = serve(
        vec![grant("camera.read"), grant("location.read")],
        // used: location ten days ago; an old camera use (60 days) is outside the 30 day window
        vec![json!({"app_id": "cam", "what": "location.read", "at": TEN_DAYS_AGO}), json!({"app_id": "cam", "what": "camera.read", "at": NOW - 60 * 86_400})],
    );
    cr::set_now_for_test(Some(NOW));
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    let _s = open("Privacy & Security");
    let review = cr::current();
    let rows = review.capability_rows(NOW);
    assert_eq!(rows.len(), 2);
    let camera = rows.iter().find(|r| r.capability.contains("camera")).unwrap();
    let location = rows.iter().find(|r| r.capability.contains("location")).unwrap();
    assert_eq!(camera.granted, "until you turn it off", "camera is granted");
    assert_eq!(camera.last_used, None, "and unused in the last 30 days");
    assert_eq!(location.granted, "until you turn it off");
    assert_eq!(location.last_used.as_deref(), Some("20 Nov"), "location is used, with its last-used date");
    // BL9005 (BL5303/BL5518): the capability list lies below the Screen lock group, i.e. below the first screen of a short window:
    // draw the pane into a tall frame so every group is painted
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    {
        let mut tall = sankasi_toolkit::render::Renderer::new(1280, 3200);
        _s.draw_active_panel(&mut tall, &sankasi_ui::theme::Theme::dark(), &mut sankasi_toolkit::text::FontCache::new(13.0), 272, 16, 700);
    }
    // drawn as two columns: a Granted column, a Used column, per row
    let texts: Vec<String> = TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    assert!(texts.iter().any(|t| t == "Granted") && texts.iter().any(|t| t == "Used in the last 30 days"), "both column titles: {texts:?}");
    assert_eq!(texts.iter().filter(|t| *t == "Not used").count(), 1, "camera reads Not used");
    assert_eq!(texts.iter().filter(|t| t.as_str() == "Used 20 Nov").count(), 1, "location reads Used with its date");
    cr::set_now_for_test(None);
    crate::tenv::remove_var("SANKASI_PERMISSIONS_SOCKET");
}

#[test]
fn bl1902_day_labels_are_calendar_days() {
    assert_eq!(cr::day_label(0), "1 Jan");
    assert_eq!(cr::day_label(TEN_DAYS_AGO), "20 Nov");
    assert_eq!(cr::day_label(1_709_164_800), "29 Feb"); // 2024 leap day
}
