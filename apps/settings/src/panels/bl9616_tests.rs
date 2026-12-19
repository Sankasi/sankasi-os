//! BL9616 (astra58/about-save-result-state): Save to Files says what happened. While the report is written the action
//! carries a 16 px progress symbol; when it lands, a 13 px line beneath the button names the saved path or the failure,
//! and a failed save is still the same button — pressing it again once the destination opens up saves.
//!
//! Everything here runs on the shipped path: the outcome is produced by `hits::perform` (the pane's own entry) writing to
//! the test thread's own HOME (`crate::tenv`), and the pane is drawn by `draw_about` (the frame the window presents).

use super::*;
use crate::panels::hits::{self, Act};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const W: u32 = 900;
const H: u32 = 1400;

/// The test thread's HOME, the directory the report is written under.
fn home() -> PathBuf {
    PathBuf::from(crate::tenv::var("HOME").expect("the test harness points HOME at a directory"))
}

/// The report's path under a HOME: `HOME/Documents/Sankasi System Report.txt`.
fn report_under(home: &Path) -> PathBuf {
    home.join("Documents").join("Sankasi System Report.txt")
}

/// Draw the About pane the way the window presents it.
fn about_frame(theme: &Theme) -> Renderer {
    let mut buf = Renderer::new(W, H);
    let mut font = FontCache::new(13.0);
    draw_about(&mut buf, theme, &mut font, 0, 0, W);
    buf
}

/// The pixels two frames of the same size differ in.
fn differing_pixels(before: &Renderer, after: &Renderer) -> usize {
    let (w, h) = before.size();
    let (aw, ah) = after.size();
    let (w, h) = (w.min(aw), h.min(ah));
    (0..h)
        .map(|y| (0..w).filter(|&x| before.pixels()[(y * w + x) as usize] != after.pixels()[(y * w + x) as usize]).count())
        .sum()
}

/// BL9616: saving to a writable destination writes the report and says where it went.
#[test]
fn bl9616_a_writable_destination_is_saved_and_says_where() {
    let dir = home();
    let outcome = hits::perform(&Act::SaveReport);
    assert!(outcome.is_ok(), "a writable destination saves: {outcome:?}");
    let path = report_under(&dir);
    assert!(path.exists(), "the report is on disk at {}", path.display());

    let now = std::time::Instant::now();
    match save_result(now) {
        Some(SaveReportResult::Saved(got)) => assert_eq!(Path::new(&got), path, "the outcome names the saved path"),
        other => panic!("the outcome is {other:?}, expected the saved path"),
    }
    assert_eq!(
        save_result_line(save_result(now).as_ref().unwrap()),
        format!("Saved to {}", path.display()),
        "the line beneath the button"
    );
    assert!(!save_in_flight(now), "a landed write is no longer in flight");
}

/// BL9616: a denied destination says it failed, and the same button still saves once the destination opens up.
#[test]
fn bl9616_a_denied_destination_fails_and_stays_retryable() {
    let dir = home();
    // the HOME itself is read-only, so its Documents folder cannot be made
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).expect("the destination can be closed");

    let outcome = hits::perform(&Act::SaveReport);
    let err = match outcome {
        Err(e) => e,
        Ok(what) => {
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).ok();
            panic!("a read-only destination saved ({what}); it should have been refused");
        }
    };
    assert!(!report_under(&dir).exists(), "nothing was written to the denied destination");

    let now = std::time::Instant::now();
    match save_result(now) {
        Some(SaveReportResult::Failed(got)) => assert!(got.contains(&err), "the outcome carries the refusal: {got}"),
        other => panic!("the outcome is {other:?}, expected the failure"),
    }
    assert!(
        save_result_line(save_result(now).as_ref().unwrap()).starts_with("Save failed:"),
        "the line beneath the button says the save failed"
    );
    assert!(!save_in_flight(now), "a refused write is no longer in flight");

    // and it is retryable: the same action, once the destination is writable again
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("the destination can be reopened");
    assert!(hits::perform(&Act::SaveReport).is_ok(), "the same button saves once the destination is writable");
    assert!(report_under(&dir).exists(), "the retry wrote the report");
}

/// BL9616: while the report is written the action carries a 16 px progress symbol of its own; once it has landed the
/// symbol is gone and the outcome line is what remains.
#[test]
fn bl9616_the_action_carries_a_16_px_progress_symbol_while_it_writes() {
    let theme = Theme::dark();

    // nothing happening: the action is bare
    set_save_in_flight(false);
    let bare = about_frame(&theme);

    // writing: the action's own progress symbol, at the spec's 16 px, is painted
    let (d, _spokes) = sankasi_toolkit::fields::spinner_size();
    assert_eq!(d, 16, "the progress symbol is {} px", d);
    set_save_in_flight(true);
    assert!(save_in_flight(std::time::Instant::now()), "the action is marked as writing");
    let busy = about_frame(&theme);
    assert!(differing_pixels(&bare, &busy) > 0, "the drawn action carries the progress symbol");

    // landed: the symbol is gone and the outcome is the line beneath the button
    let outcome = hits::perform(&Act::SaveReport);
    assert!(outcome.is_ok(), "the report saves: {outcome:?}");
    assert!(!save_in_flight(std::time::Instant::now()), "a landed write shows no progress symbol");
    let settled = about_frame(&theme);
    assert!(differing_pixels(&busy, &settled) > 0, "the outcome is drawn where the symbol was");
}
