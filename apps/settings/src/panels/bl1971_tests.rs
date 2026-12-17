//! BL1971: a connect marks its own network's row pending and a failure is told inside that row; the pane's geometry does not change
//! between idle, pending, settled and failed.
use super::*;
use crate::network::{NetworkStatus, Snapshot, WifiNetwork};

fn nets() -> Vec<WifiNetwork> {
    ["Home", "Office", "Cafe"].iter().enumerate().map(|(i, s)| WifiNetwork { ssid: s.to_string(), signal_strength: 80 - i as u8 * 10, secured: false, connected: false, key_mgmt: 0 }).collect()
}

fn snap(connecting: Option<&str>, failed: Option<(&str, &str)>, pending: bool) -> Snapshot {
    Snapshot {
        status: NetworkStatus { wifi_enabled: true, ..Default::default() },
        networks: nets(),
        adapter: true,
        available: true,
        pending,
        message: failed.map(|f| f.1.to_string()).or_else(|| connecting.map(|c| format!("Connecting to {c}…"))),
        connecting: connecting.map(String::from),
        failed: failed.map(|(a, b)| (a.to_string(), b.to_string())),
        ..Default::default()
    }
}

/// (texts drawn with their y, row rectangle of "Office", content bottom)
fn draw(s: Snapshot) -> (Vec<(String, i32)>, (i32, i32), i32) {
    let theme = Theme::dark();
    let mut buf = Renderer::new(1000, 1000);
    buf.clear(theme.bg);
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    hits::clear();
    draw_network_snapshot(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 700, s);
    let log: Vec<(String, i32)> = TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, y)| (t.clone(), *y)).collect());
    // the Office row: its connect hit (while enabled) or its text position
    let row_top = hits::all().into_iter().find(|h| matches!(&h.act, Act::WifiConnect(n) if n == "Office")).map(|h| h.y);
    let office_y = row_top.unwrap_or_else(|| {
        let y = log_find(&log, "Office");
        y.1 - 4
    });
    (log.clone(), (office_y, office_y + 36), content_bottom())
}

fn log_find(log: &[(String, i32)], text: &str) -> (String, i32) {
    log.iter().find(|(t, _)| t == text).cloned().unwrap_or_else(|| panic!("{text} is drawn: {log:?}"))
}

#[test]
fn bl1971_the_connecting_row_is_pending_then_settled_a_failure_is_inside_its_row_and_the_height_never_changes() {
    let (idle_log, _, idle_h) = draw(snap(None, None, false));
    assert!(idle_log.iter().filter(|(t, _)| t == "Connect").count() == 3, "idle: three Connect actions");

    // pending: only Office says Connecting…, the others keep their action; geometry identical
    let (log, row, h) = draw(snap(Some("Office"), None, true));
    let connecting = log_find(&log, "Connecting…");
    assert!(connecting.1 >= row.0 - 4 && connecting.1 < row.1, "Connecting… is drawn in Office's row: {connecting:?} vs {row:?}");
    assert_eq!(log.iter().filter(|(t, _)| t == "Connecting…").count(), 1, "one row only");
    assert_eq!(h, idle_h, "pending leaves the pane's height unchanged");

    // settled: back to the plain row
    let (log, _, h) = draw(snap(None, None, false));
    assert!(!log.iter().any(|(t, _)| t == "Connecting…"));
    assert_eq!(h, idle_h);

    // an error: told inside Office's row, once (not also in the summary), same height
    let why = "Wrong password for Office.";
    let (log, row, h) = draw(snap(None, Some(("Office", why)), false));
    let at = log_find(&log, why);
    assert!(at.1 >= row.0 && at.1 < row.1, "the error is inside Office's row rectangle: y={} row {row:?}", at.1);
    assert_eq!(log.iter().filter(|(t, _)| t == why).count(), 1, "said once");
    assert_eq!(h, idle_h, "the error leaves the pane's height unchanged");
}
