//! BL10001 (files/stray-blue-square, P1): VERIFY FAIL of BL9783 on PC5, build 00f9b48 (16 Dec),
//! private headless compositor on PC5's GPU, dark and light — "a blue square of about 16 px stands
//! in the empty list area (near 755,418 logical) of a folder with two files, with nothing
//! selected."
//!
//! The square was BL9612's pending-navigation feedback: a 16 px `theme.accent` block painted at the
//! centre of the Files content area by `draw_frame` (`fill_rect_alpha(sx, sy, 16, 16, accent, a)`,
//! its own comment calling it a "simple pulsing dot"). Its x is `sidebar_w + (w - sidebar_w)/2 - 8`
//! and its y the vertical middle of the content area — for the capture's window that is the
//! (755, 418) the row names, in the empty part of the list, over a folder that had already listed.
//!
//! Two things were wrong with it, and both are pinned here.
//!
//! 1. It was a solid accent block over the listing, not a treatment. The app already has one busy
//!    treatment — BL1756's indeterminate arc spinner and the word "Loading" in the status strip —
//!    and that is where a pending navigation is signalled now, so nothing can land on the rows.
//! 2. It never went away, which is why the capture shows it at all. BL9612 cleared its
//!    `pending_nav_start` flag only from the listing worker's `Done`/`Disconnected`, but most
//!    navigations spawn no worker: `reload` lists a folder under `FIRST_PAGE` (256) in full on the
//!    calling thread, and so do a virtual destination, the elevated view and a folder that cannot
//!    be opened. A folder with two files therefore kept the flag set for the life of the window.
//!
//! So: no navigation outcome leaves the flag set, a large folder is still pending until its listing
//! arrives (the flag keeps meaning what BL9612 said it meant), and on a rendered frame a pending
//! navigation paints nothing over the listing while the status strip still says so.
use super::*;
use sankasi_toolkit::{render::u32_to_rgb, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::time::{Duration, Instant};

/// The capture's folder: two files, nothing selected, and the window's own listing mode
/// (`set_async_listing(true)`, main.rs — what the shipped window sets before its first frame).
fn two_file_folder() -> (tempfile::TempDir, FileModel) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("notes.txt"), b"hello").unwrap();
    std::fs::write(dir.path().join("photo.png"), b"\x89PNG\r\n\x1a\n").unwrap();
    let mut m = FileModel::new();
    m.set_async_listing(true);
    (dir, m)
}

/// A folder big enough that `reload` streams the rest from a worker (`entries >= FIRST_PAGE`).
fn large_folder(n: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..n {
        std::fs::write(dir.path().join(format!("file_{i:05}.txt")), b"x").unwrap();
    }
    dir
}

fn drain(m: &mut FileModel) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while m.is_loading() {
        m.pump_listing(4);
        assert!(Instant::now() < deadline, "the listing never finished");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The capture's case: a folder with two files lists in full on the calling thread, so no worker
/// exists to clear BL9612's flag. Before BL10001 the flag stayed set and its accent block stood
/// over the listing for the life of the window.
#[test]
fn bl10001_a_two_file_folder_is_not_left_pending() {
    let (dir, mut m) = two_file_folder();
    m.navigate_to(dir.path().to_str().unwrap());
    assert_eq!(m.entries().len(), 2, "the folder listed");
    assert!(!m.is_loading(), "two files need no listing worker");
    assert!(m.pending_nav_start.is_none(),
        "BL10001: a navigation to a folder under FIRST_PAGE resolved on the calling thread — \
         nothing will ever clear pending_nav_start, so it must be cleared here");
    assert!(!m.nav_pending());
}

/// A virtual destination (Recent, Starred, the overview, Rules, Duplicates) loads its entries on
/// the calling thread too, so it left the flag set the same way.
#[test]
fn bl10001_a_virtual_destination_is_not_left_pending() {
    let mut m = FileModel::new();
    m.set_async_listing(true);
    for path in ["sankasi://recent", "sankasi://starred", "sankasi://home", "sankasi://rules", "sankasi://duplicates"] {
        m.navigate_to(path);
        assert!(m.pending_nav_start.is_none(),
            "BL10001: {path} lists on the calling thread, so the pending navigation must be over");
    }
}

/// A rejected request ends at `navigate_to` with no listing at all — the same leak from the other
/// side, and the one a stray click on a deleted folder would hit.
#[test]
fn bl10001_a_rejected_path_is_not_left_pending() {
    let mut m = FileModel::new();
    m.set_async_listing(true);
    let missing = std::env::temp_dir().join("bl10001-no-such-folder");
    let _ = std::fs::remove_dir_all(&missing);
    m.navigate_to(missing.to_str().unwrap());
    assert!(m.pending_nav_start.is_none(),
        "BL10001: a navigation that was rejected has no listing to resolve it — the pending \
         navigation must be over");
    // and a path that is a file, not a directory
    let (dir, mut m2) = two_file_folder();
    let file = dir.path().join("notes.txt");
    m2.navigate_to(file.to_str().unwrap());
    assert!(m2.pending_nav_start.is_none(), "BL10001: a file is not a directory either");
}

/// The flag keeps BL9612's meaning: a folder whose rest streams from a worker is pending until that
/// worker reports, and the 200 ms delay is still the delay BL9612 asked for.
#[test]
fn bl10001_a_streamed_folder_is_pending_until_its_listing_arrives() {
    let dir = large_folder(crate::model::FIRST_PAGE + 40);
    let mut m = FileModel::new();
    m.set_async_listing(true);
    m.navigate_to(dir.path().to_str().unwrap());
    assert!(m.is_loading(), "a folder over FIRST_PAGE streams from a worker");
    assert!(m.pending_nav_start.is_some(), "and the navigation is pending while it does");
    assert!(!m.nav_pending(), "BL9612's 200 ms delay holds: a request just made is not yet signalled");
    drain(&mut m);
    assert!(m.pending_nav_start.is_none(), "BL10001: the worker's Done ends the pending navigation");
    assert!(!m.nav_pending());
}

/// The gate itself, without waiting on a worker: `nav_pending` is BL9612's 200 ms and nothing else.
#[test]
fn bl10001_nav_pending_is_the_200_ms_gate() {
    let delay = crate::model::NAV_PENDING_DELAY_MS;
    let mut m = FileModel::new();
    m.pending_nav_start = Some(Instant::now());
    assert!(!m.nav_pending(), "a request under {delay} ms is not signalled");
    m.pending_nav_start = Some(Instant::now() - Duration::from_millis(delay + 50));
    assert!(m.nav_pending(), "a request older than {delay} ms is");
    m.pending_nav_start = None;
    assert!(!m.nav_pending());
}

/// Navigating away mid-listing: the worker is cancelled, so it never reports a Done, and the new
/// folder lists on the calling thread. Nothing may be left pending.
#[test]
fn bl10001_navigating_away_ends_the_previous_request() {
    let dir = large_folder(crate::model::FIRST_PAGE + 40);
    let mut m = FileModel::new();
    m.set_async_listing(true);
    m.navigate_to(dir.path().to_str().unwrap());
    assert!(m.is_loading() && m.pending_nav_start.is_some(), "the first folder is still streaming");
    let other = tempfile::tempdir().unwrap();
    m.navigate_to(other.path().to_str().unwrap());
    assert!(!m.is_loading(), "the cancelled job is gone");
    assert!(m.pending_nav_start.is_none(),
        "BL10001: a cancelled worker never reports a Done, so navigating away must end the \
         pending navigation");
}

/// The visible half. On a rendered frame a pending navigation paints nothing over the listing — the
/// frame with one is pixel-identical to the frame without one across the whole content area — while
/// the status strip still says the folder is loading, so BL9612's feedback survives the move.
#[test]
fn bl10001_a_pending_navigation_paints_nothing_over_the_listing() {
    let (dir, mut base) = two_file_folder();
    base.navigate_to(dir.path().to_str().unwrap());
    let path = dir.path().to_str().unwrap().to_string();

    let frame = |pending: bool, theme: &Theme| -> Vec<u32> {
        let mut m = FileModel::new();
        m.set_async_listing(true);
        m.navigate_to(&path);
        if pending {
            // 500 ms old: past BL9612's delay, so the old code would have drawn its block
            m.pending_nav_start = Some(Instant::now() - Duration::from_millis(500));
        }
        busy::FORCE.with(|f| f.set(None));
        layout::reset_sidebar_w();
        layout::set_unified(false);
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let mut frame = Renderer::new_scaled_f(900, 480, 1.0);
        draw_frame(&mut frame, theme, &mut font, &mut icons, &m, &Sidebar::new(), &Toolbar::new(), &ContentView::new());
        frame.pixels().to_vec()
    };

    for theme in [Theme::dark(), Theme::light()] {
        let quiet = frame(false, &theme);
        let pending = frame(true, &theme);
        let (w, h) = (900usize, 480usize);
        let sidebar_w = layout::sidebar_w() as usize;
        let status_y = h - 28;

        // the content area: right of the rail, above the status strip — the capture's "empty list area"
        let over_listing: usize = (sidebar_w..w)
            .flat_map(|x| (0..status_y).map(move |y| (x, y)))
            .filter(|&(x, y)| quiet[y * w + x] != pending[y * w + x])
            .count();
        assert_eq!(over_listing, 0,
            "{}: a pending navigation still paints {} px over the listing — the stray blue square \
             of BL9612 is back", theme.dark, over_listing);

        // and the feedback is in the status strip now, not gone
        let in_strip: usize = (sidebar_w..w)
            .flat_map(|x| (status_y..h).map(move |y| (x, y)))
            .filter(|&(x, y)| quiet[y * w + x] != pending[y * w + x])
            .count();
        assert!(in_strip > 20,
            "{}: a pending navigation shows nothing at all — BL9612's feedback must live in the \
             status strip's spinner, {in_strip} px differ there", theme.dark);

        // the square the row describes was accent-coloured and roughly 16 px on a side; whatever is
        // left in the content area must not be that. (Nothing is: the two frames are identical.)
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let stray = (sidebar_w..w)
            .flat_map(|x| (0..status_y).map(move |y| (x, y)))
            .filter(|&(x, y)| {
                let c = u32_to_rgb(pending[y * w + x]);
                (0..3).all(|i| (c[i] as i32 - accent[i] as i32).abs() <= 6)
            })
            .count();
        let quiet_accent = (sidebar_w..w)
            .flat_map(|x| (0..status_y).map(move |y| (x, y)))
            .filter(|&(x, y)| {
                let c = u32_to_rgb(quiet[y * w + x]);
                (0..3).all(|i| (c[i] as i32 - accent[i] as i32).abs() <= 6)
            })
            .count();
        assert_eq!(stray, quiet_accent,
            "{}: the content area carries accent pixels with a pending navigation that it does not \
             carry without one ({stray} vs {quiet_accent})", theme.dark);
    }
}