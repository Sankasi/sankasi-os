//! BL3467: a failed install on the app page: the code and a two-line message, Retry for 24 hours that resumes, and Report Issue after the third
//! failure in a row. Drawn on real frames and clicked.
use crate::install_failure::{Failure, Ledger};
use crate::state::{StoreState, Tab};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::Theme;

fn app_state(dir: &std::path::Path, consecutive: u32, failed_ago: u64) -> StoreState {
    let mut s = StoreState::new();
    s.failures = Ledger::load(dir.join("f.json"));
    let app = s.catalog.all_by_name().first().map(|a| (*a).clone()).expect("the demo catalog has an app");
    s.selected_app = Some(app.clone());
    s.active_tab = Tab::AppPage;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    s.record_failure_for_test(Failure {
        pkg: app.package_name.clone(),
        code: "SK-NET-01".into(),
        message: "Network error: connection reset by peer while fetching a very long repository path that goes on and on and on, so that the message cannot fit on two lines of the app page at all. Check your internet connection and try again.".into(),
        failed_at: now - failed_ago,
        consecutive,
        checkpoint_bytes: 12_000_000,
        total_bytes: 40_000_000,
    });
    s.tx_error = Some("Could not install".into());
    s
}

fn frame(s: &StoreState) -> Renderer {
    let theme = Theme::dark();
    let mut buf = Renderer::new(1100, 760);
    let mut font = FontCache::new(13.0);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    crate::ui_app_page::draw(&mut buf, &theme, &mut font, 0, 0, 1100, 760, s);
    buf
}

fn hit(s: &StoreState, marker: &str) -> Option<(i32, i32, i32, i32)> {
    s.page_hits.borrow().iter().find(|(_, m)| m == marker).map(|(r, _)| *r)
}

#[test]
fn the_failure_shows_its_code_and_retry_and_no_report_before_the_third() {
    let d = tempfile::tempdir().unwrap();
    let s = app_state(d.path(), 1, 60);
    let _ = frame(&s);
    assert!(hit(&s, "__retry__").is_some(), "Retry is there");
    assert!(hit(&s, "__report__").is_none(), "Report Issue is not, after one failure");
    let lines = crate::ui_app_page::failure_lines(&s, 400).expect("a failure to show");
    assert!(lines.len() <= 2, "at most two lines: {lines:?}");
    // BL4902: plain language — no raw error code on screen.
    assert!(!lines.concat().contains("SK-NET-01"), "{lines:?}");
    assert!(lines.concat().contains("Could not install"), "{lines:?}");
    assert!(lines.last().unwrap().ends_with('\u{2026}'), "cut with an ellipsis: {lines:?}");
}

#[test]
fn after_three_failures_report_issue_appears_beside_retry() {
    let d = tempfile::tempdir().unwrap();
    let s = app_state(d.path(), 3, 60);
    let _ = frame(&s);
    let (r, rep) = (hit(&s, "__retry__").unwrap(), hit(&s, "__report__").expect("Report Issue"));
    assert!(rep.0 + rep.2 <= r.0, "Report Issue sits left of Retry");
}

#[test]
fn retry_is_gone_after_24_hours() {
    let d = tempfile::tempdir().unwrap();
    let s = app_state(d.path(), 1, 24 * 3600 + 120);
    let _ = frame(&s);
    assert!(hit(&s, "__retry__").is_none());
}

#[test]
fn clicking_retry_installs_again_and_report_issue_asks_for_the_diagnostics() {
    let d = tempfile::tempdir().unwrap();
    let mut s = app_state(d.path(), 3, 60);
    let pkg = s.selected_app.as_ref().unwrap().package_name.clone();
    let _ = frame(&s);
    let r = hit(&s, "__report__").unwrap();
    assert_eq!(s.handle_click(r.0 + 4, r.1 + 4, 1100), crate::state::ClickAction::ReportIssue(pkg.clone()));
    let r = hit(&s, "__retry__").unwrap();
    let act = s.handle_click(r.0 + 4, r.1 + 4, 1100);
    // BL3980: an app that lists permissions asks for consent before it installs (the permissions sheet), so Retry reaches the install
    // request either as the install itself or as that sheet; both are the install path resumed.
    let installs = matches!(act, crate::state::ClickAction::Install(ref p) if *p == pkg);
    let asks_consent = act == crate::state::ClickAction::Redraw && s.permissions_active();
    assert!(installs || asks_consent, "{act:?}");
}

#[test]
fn a_failed_install_event_is_recorded_with_its_count_and_a_success_forgets_it() {
    let d = tempfile::tempdir().unwrap();
    let mut s = StoreState::new();
    s.failures = Ledger::load(d.path().join("f.json"));
    for n in 1..=3 {
        s.apply_worker_event(crate::state::WorkerEvent::InstallFailed { pkg: "vim".into(), code: "SK-NET-01".into(), message: "Network error".into(), checkpoint_bytes: 1000 * n, total_bytes: 9000 });
        assert_eq!(s.failure_for("vim").unwrap().consecutive, n as u32);
    }
    assert!(s.failure_for("vim").unwrap().report_available());
    s.apply_worker_event(crate::state::WorkerEvent::Done { op: crate::state::TxOp::Install, pkg: "vim".into(), result: Ok(()) });
    assert!(s.failure_for("vim").is_none());
}

#[test]
fn report_issue_opens_help_with_the_diagnostics_file() {
    let cmd = crate::install_failure::help_command(std::path::Path::new("/tmp/d.json"));
    assert_eq!(cmd, ["sankasi-help", "--topic", "report-issue", "--diagnostics", "/tmp/d.json"]);
}
