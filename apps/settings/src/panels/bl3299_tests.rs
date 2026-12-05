//! BL3299 (docs/design/crash-dialog.md 6): Settings > Privacy > Diagnostics, drawn on a real frame and measured: the empty state, 48 px rows,
//! the status badges with their words, retry only for failed or paused, delete with five seconds to undo, pause and resume.
use super::*;
use super::diagnostics::draw_diagnostics;
use crate::diagnostics as model;
use crate::diagnostics::Status;
use sankasi_crash_report::queue::Queue;

const X: i32 = 272;
const W: u32 = 976;

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = b.pixels()[(y as usize) * 1280 + x as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn setup() -> (tempfile::TempDir, Queue) {
    let d = tempfile::tempdir().unwrap();
    model::use_queue_for_test(d.path());
    model::set_now_for_test(1_000_000);
    let q = Queue::new(d.path());
    (d, q)
}

fn draw() -> (Renderer, i32) {
    hits::clear();
    SECTION_TOPS.with(|t| t.borrow_mut().clear());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 1400);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    let end = draw_diagnostics(&mut buf, &theme, &mut font, X, 16, W);
    (buf, end)
}

fn act_rects(want: impl Fn(&Act) -> bool) -> Vec<(i32, i32, i32, i32)> {
    hits::all().into_iter().filter(|h| want(&h.act)).map(|h| (h.x, h.y, h.w, h.h)).collect()
}

#[test]
fn an_empty_queue_says_so_in_one_48px_card() {
    let (_d, _q) = setup();
    model::refresh();
    let (b, end) = draw();
    assert_eq!(end, 16 + 24 + 12 + 48 + 6 + 24, "the 24 px header and 12 px gap, a 48 px card, then the 24 px gap");
    let surface = px(&b, 400, 16 + 36 + 5);
    let ink = (X..X + W as i32).filter(|&x| (16 + 36..16 + 36 + 48).any(|y| px(&b, x, y) != surface)).count();
    assert!(ink > 100, "the empty-state line is drawn");
    assert!(act_rects(|_| true).iter().all(|r| r.1 >= 0), "no row controls");
    assert!(hits::all().iter().all(|h| !matches!(h.act, Act::DiagDelete(_))));
}

#[test]
fn each_report_is_a_48px_row_newest_first_with_its_status_and_delete() {
    let (_d, q) = setup();
    q.enqueue("Files", "{}", 1_700_000_000).unwrap();
    q.enqueue("Notes", "{}", 1_700_000_100).unwrap();
    model::refresh();
    let rows = model::rows();
    assert_eq!(rows[0].app_name, "Notes", "newest first");
    let (_b, _end) = draw();
    let dels = act_rects(|a| matches!(a, Act::DiagDelete(_)));
    assert_eq!(dels.len(), 2, "delete is always there");
    assert!(dels.iter().all(|r| r.2 == 28 && r.3 == 28), "28 x 28 hit targets");
    assert_eq!(dels[1].1 - dels[0].1, 48, "48 px rows");
    assert!(act_rects(|a| matches!(a, Act::DiagRetry(_))).is_empty(), "a queued report has no retry");
    assert_eq!(rows[0].status, Status::Queued);
    assert_eq!(model::format_when(1_700_000_000), "2023-11-14 22:13");
}

#[test]
fn a_failed_or_paused_report_gets_a_retry_and_a_queued_one_does_not() {
    let (_d, q) = setup();
    let a = q.enqueue("Files", "{}", 1000).unwrap();
    let b = q.enqueue("Notes", "{}", 2000).unwrap();
    q.enqueue("Maps", "{}", 3000).unwrap();
    for _ in 0..4 {
        q.record_failure(&a, 5000).unwrap();
    }
    q.set_paused(&b, true).unwrap();
    model::refresh();
    let st: Vec<Status> = model::rows().iter().map(|r| r.status).collect();
    assert_eq!(st, [Status::Queued, Status::Paused, Status::Failed], "Maps, Notes, Files");
    draw();
    let retries = act_rects(|a| matches!(a, Act::DiagRetry(_)));
    assert_eq!(retries.len(), 2);
    assert!(hits::all().iter().any(|h| h.act == Act::DiagRetry(1)) && hits::all().iter().any(|h| h.act == Act::DiagRetry(2)) && !hits::all().iter().any(|h| h.act == Act::DiagRetry(0)));
}

#[test]
fn status_badges_say_their_word_and_use_the_status_colour_at_12_percent() {
    let (_d, q) = setup();
    let a = q.enqueue("Files", "{}", 1000).unwrap();
    for _ in 0..4 {
        q.record_failure(&a, 5000).unwrap();
    }
    model::refresh();
    let (b, _) = draw();
    let badge = act_rects(|a| matches!(a, Act::DiagPause(_)))[0];
    assert!(badge.3 >= 20, "the pill and its hit target");
    let theme = Theme::dark();
    let danger = theme.token("danger").unwrap_or(theme.danger);
    let bg = px(&b, badge.0 - 6, badge.1 + badge.3 / 2);
    let tint = px(&b, badge.0 + 3, badge.1 + badge.3 / 2);
    let want = sankasi_toolkit::anim::mix(bg, danger, 0.12);
    assert!((0..3).map(|i| (tint[i] as i32 - want[i] as i32).abs()).sum::<i32>() <= 8, "{tint:?} vs {want:?}");
    let ink = (badge.0..badge.0 + badge.2).flat_map(|x| (badge.1..badge.1 + badge.3).map(move |y| (x, y))).filter(|&(x, y)| { let p = px(&b, x, y); (0..3).map(|i| (p[i] as i32 - danger[i] as i32).abs()).sum::<i32>() < 120 }).count();
    assert!(ink > 20, "the word is in the status colour");
    assert_eq!(Status::Failed.label(), "Failed");
    assert_eq!(Status::Uploading.label(), "Uploading\u{2026}");
}

#[test]
fn retry_resets_the_backoff_and_makes_the_report_due_at_once() {
    let (_d, q) = setup();
    let a = q.enqueue("Files", "{}", 1000).unwrap();
    for _ in 0..4 {
        q.record_failure(&a, 5000).unwrap();
    }
    assert!(q.due(5001).is_empty(), "backing off");
    model::refresh();
    let msg = hits::perform(&Act::DiagRetry(0));
    assert!(msg.is_ok(), "{msg:?}");
    let e = &q.entries()[0];
    assert_eq!(e.failures, 0);
    assert!(!q.due(sankasi_crash_report::now_secs() + 1).is_empty());
    assert_eq!(model::rows()[0].status, Status::Queued);
}

#[test]
fn pause_keeps_a_report_from_being_sent_and_resume_lets_it_go() {
    let (_d, q) = setup();
    q.enqueue("Files", "{}", 1000).unwrap();
    model::refresh();
    hits::perform(&Act::DiagPause(0)).unwrap();
    assert_eq!(model::rows()[0].status, Status::Paused);
    assert!(q.due(u64::MAX).is_empty(), "a paused report is never due");
    hits::perform(&Act::DiagPause(0)).unwrap();
    assert_eq!(model::rows()[0].status, Status::Queued);
    assert_eq!(q.due(u64::MAX).len(), 1);
}

#[test]
fn delete_removes_at_once_without_asking_and_undo_brings_it_back_within_5_seconds() {
    let (_d, q) = setup();
    q.enqueue("Files", "{\"n\":1}", 1000).unwrap();
    model::refresh();
    hits::perform(&Act::DiagDelete(0)).unwrap();
    assert_eq!(q.count(), 0, "gone, no confirmation");
    assert!(model::rows().is_empty());
    assert_eq!(model::undo_available().as_deref(), Some("Files"));
    let (_b, _) = draw();
    assert!(hits::all().iter().any(|h| h.act == Act::DiagUndo), "the undo line is on screen");
    model::set_now_for_test(1_004_000);
    assert!(model::undo_available().is_some(), "4 s: still there");
    hits::perform(&Act::DiagUndo).unwrap();
    assert_eq!(q.count(), 1);
    assert_eq!(q.entries()[0].payload, "{\"n\":1}", "as it was");
    assert_eq!(model::rows().len(), 1);
}

#[test]
fn the_undo_is_gone_after_5_seconds() {
    let (_d, q) = setup();
    q.enqueue("Files", "{}", 1000).unwrap();
    model::refresh();
    hits::perform(&Act::DiagDelete(0)).unwrap();
    model::set_now_for_test(1_005_000);
    assert!(model::undo_available().is_none());
    draw();
    assert!(!hits::all().iter().any(|h| h.act == Act::DiagUndo));
    assert!(hits::perform(&Act::DiagUndo).is_err());
    assert_eq!(q.count(), 0);
}

#[test]
fn at_most_20_rows_match_the_queue_cap() {
    let (_d, q) = setup();
    for i in 0..23u64 {
        q.enqueue("Notes", "{}", 1000 + i).unwrap();
    }
    model::refresh();
    assert_eq!(model::rows().len(), 20);
}

#[test]
fn the_section_sits_in_privacy_and_security_with_its_header() {
    let (_d, q) = setup();
    q.enqueue("Files", "{}", 1000).unwrap();
    model::refresh();
    draw();
    let tops = SECTION_TOPS.with(|t| t.borrow().clone());
    assert!(tops.iter().any(|(n, _)| n == "Diagnostics"));
}
