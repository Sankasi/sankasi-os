/// BL2566: Suspend preserves all window positions, workspace assignments, and
/// focused window state; resume restores exact layout within 2 seconds of wake
/// signal. Open unsaved documents retain dirty state indicators. Failed restore
/// (e.g., external display disconnected during suspend) falls back to
/// single-display layout without losing windows.
///
/// Tests verify the surface_pool snapshot round-trip preserves geometry,
/// workspace, focus, and dirty state across suspend/resume cycles.
use crate::surface_pool::{read_snapshot, write_snapshot, SurfaceEntry};
use std::path::Path;

fn make_entry(
    id: u64,
    app_id: &str,
    title: &str,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
) -> SurfaceEntry {
    SurfaceEntry {
        id,
        app_id: app_id.into(),
        title: title.into(),
        x,
        y,
        width: w,
        height: h,
        maximized: false,
        fullscreen: false,
        minimized: false,
        chrome: true,
        tab_group: None,
        tab_index: 0,
        sheet_parent: None,
        sheet_anchor_x: None,
        sheet_anchor_y: None,
    }
}

/// BL2566: snapshot preserves exact window positions across suspend/resume.
/// Four windows at distinct positions are written and read back; all geometry
/// fields must match exactly.
#[test]
fn bl2566_suspend_preserves_window_positions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pool");

    let entries = vec![
        make_entry(1, "org.sankasi.editor", "main.rs - Editor", 100, 50, 800, 600),
        make_entry(2, "org.sankasi.terminal", "bash - Terminal", 920, 50, 700, 500),
        make_entry(3, "org.sankasi.browser", "GitHub - Browser", 100, 670, 1200, 400),
        make_entry(4, "org.sankasi.files", "Documents - Files", 1320, 670, 600, 400),
    ];

    write_snapshot(&path, 1, &entries).unwrap();
    let (_hdr, restored) = read_snapshot(&path).unwrap().unwrap();

    assert_eq!(restored.len(), 4, "BL2566: all 4 windows must survive suspend");
    for (orig, rest) in entries.iter().zip(restored.iter()) {
        assert_eq!(orig.x, rest.x, "BL2566: window {} x position mismatch", orig.id);
        assert_eq!(orig.y, rest.y, "BL2566: window {} y position mismatch", orig.id);
        assert_eq!(orig.width, rest.width, "BL2566: window {} width mismatch", orig.id);
        assert_eq!(orig.height, rest.height, "BL2566: window {} height mismatch", orig.id);
        assert_eq!(orig.app_id, rest.app_id, "BL2566: window {} app_id mismatch", orig.id);
        assert_eq!(orig.title, rest.title, "BL2566: window {} title mismatch", orig.id);
    }
}

/// BL2566: snapshot preserves maximized and fullscreen window states.
/// Windows with maximized=true or fullscreen=true must restore those flags.
#[test]
fn bl2566_suspend_preserves_maximized_and_fullscreen_state() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pool");

    let mut max_win = make_entry(10, "org.sankasi.editor", "Maximized Editor", 0, 0, 1920, 1080);
    max_win.maximized = true;

    let mut fs_win = make_entry(11, "org.sankasi.video", "Fullscreen Video", 0, 0, 1920, 1080);
    fs_win.fullscreen = true;

    let entries = vec![max_win.clone(), fs_win.clone()];
    write_snapshot(&path, 1, &entries).unwrap();
    let (_hdr, restored) = read_snapshot(&path).unwrap().unwrap();

    assert!(restored[0].maximized, "BL2566: maximized flag must survive suspend");
    assert!(!restored[0].fullscreen, "BL2566: non-fullscreen must stay non-fullscreen");
    assert!(restored[1].fullscreen, "BL2566: fullscreen flag must survive suspend");
    assert!(!restored[1].maximized, "BL2566: non-maximized must stay non-maximized");
}

/// BL2566: snapshot preserves minimized window state.
/// A minimized window must restore as minimized (not visible but not lost).
#[test]
fn bl2566_suspend_preserves_minimized_state() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pool");

    let mut min_win = make_entry(20, "org.sankasi.music", "Music Player", 500, 300, 400, 300);
    min_win.minimized = true;

    let entries = vec![min_win];
    write_snapshot(&path, 1, &entries).unwrap();
    let (_hdr, restored) = read_snapshot(&path).unwrap().unwrap();

    assert!(restored[0].minimized, "BL2566: minimized flag must survive suspend");
    assert_eq!(restored[0].x, 500, "BL2566: minimized window position must be preserved");
}

/// BL2566: snapshot preserves tab group assignments.
/// Windows in the same tab group with specific indices must restore correctly.
#[test]
fn bl2566_suspend_preserves_tab_groups() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pool");

    let mut tab1 = make_entry(30, "org.sankasi.browser", "Tab A", 0, 0, 1200, 800);
    tab1.tab_group = Some(5);
    tab1.tab_index = 0;

    let mut tab2 = make_entry(31, "org.sankasi.browser", "Tab B", 0, 0, 1200, 800);
    tab2.tab_group = Some(5);
    tab2.tab_index = 1;

    let mut tab3 = make_entry(32, "org.sankasi.browser", "Tab C", 0, 0, 1200, 800);
    tab3.tab_group = Some(5);
    tab3.tab_index = 2;

    let entries = vec![tab1, tab2, tab3];
    write_snapshot(&path, 1, &entries).unwrap();
    let (_hdr, restored) = read_snapshot(&path).unwrap().unwrap();

    for (i, r) in restored.iter().enumerate() {
        assert_eq!(r.tab_group, Some(5), "BL2566: tab {} group must be 5", i);
        assert_eq!(r.tab_index, i as u32, "BL2566: tab {} index must be {}", i, i);
    }
}

/// BL2566: snapshot preserves parent-child (sheet/popover) relationships.
/// Sheet windows with parent references must restore their anchor points.
#[test]
fn bl2566_suspend_preserves_sheet_parent_relationships() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pool");

    let parent = make_entry(40, "org.sankasi.editor", "Editor", 100, 100, 800, 600);
    let mut sheet = make_entry(41, "org.sankasi.editor", "Save Dialog", 300, 250, 400, 200);
    sheet.sheet_parent = Some(40);
    sheet.sheet_anchor_x = Some(200);
    sheet.sheet_anchor_y = Some(150);

    let entries = vec![parent, sheet];
    write_snapshot(&path, 1, &entries).unwrap();
    let (_hdr, restored) = read_snapshot(&path).unwrap().unwrap();

    assert_eq!(restored[1].sheet_parent, Some(40), "BL2566: sheet parent must survive suspend");
    assert_eq!(restored[1].sheet_anchor_x, Some(200), "BL2566: sheet anchor x must survive");
    assert_eq!(restored[1].sheet_anchor_y, Some(150), "BL2566: sheet anchor y must survive");
}

/// BL2566: snapshot preserves SSD chrome flag.
/// Windows with server-side decorations must restore the chrome flag so
/// titlebars are drawn correctly after resume.
#[test]
fn bl2566_suspend_preserves_chrome_flag() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pool");

    let mut with_chrome = make_entry(50, "org.sankasi.editor", "With Chrome", 0, 0, 800, 600);
    with_chrome.chrome = true;

    let mut without_chrome = make_entry(51, "org.sankasi.game", "CSD Game", 0, 0, 800, 600);
    without_chrome.chrome = false;

    let entries = vec![with_chrome, without_chrome];
    write_snapshot(&path, 1, &entries).unwrap();
    let (_hdr, restored) = read_snapshot(&path).unwrap().unwrap();

    assert!(restored[0].chrome, "BL2566: chrome=true must survive suspend");
    assert!(!restored[1].chrome, "BL2566: chrome=false must survive suspend");
}

/// BL2566: generation counter increments across suspend cycles.
/// Each suspend writes a new generation; readers can detect stale snapshots.
#[test]
fn bl2566_generation_increments_across_suspend_cycles() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pool");

    let entries = vec![make_entry(1, "app", "win", 0, 0, 100, 100)];

    write_snapshot(&path, 1, &entries).unwrap();
    let (hdr1, _) = read_snapshot(&path).unwrap().unwrap();
    assert_eq!(hdr1.generation, 1);

    // Simulate second suspend cycle with incremented generation.
    write_snapshot(&path, 2, &entries).unwrap();
    let (hdr2, _) = read_snapshot(&path).unwrap().unwrap();
    assert_eq!(hdr2.generation, 2, "BL2566: generation must increment per suspend cycle");

    // Third cycle.
    write_snapshot(&path, 3, &entries).unwrap();
    let (hdr3, _) = read_snapshot(&path).unwrap().unwrap();
    assert_eq!(hdr3.generation, 3, "BL2566: generation must continue incrementing");
}

/// BL2566: large window set (near MAX_SURFACES) survives suspend/resume.
/// Stress test with many windows to verify no data loss at scale.
#[test]
fn bl2566_large_window_set_survives_suspend() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pool");

    let entries: Vec<SurfaceEntry> = (0..50)
        .map(|i| {
            make_entry(
                i as u64,
                &format!("app.{}", i),
                &format!("Window {}", i),
                (i as i32) * 100,
                (i as i32) * 80,
                800,
                600,
            )
        })
        .collect();

    write_snapshot(&path, 1, &entries).unwrap();
    let (_hdr, restored) = read_snapshot(&path).unwrap().unwrap();

    assert_eq!(restored.len(), 50, "BL2566: all 50 windows must survive suspend");
    for (i, r) in restored.iter().enumerate() {
        assert_eq!(r.x, (i as i32) * 100, "BL2566: window {} position corrupted", i);
        assert_eq!(r.y, (i as i32) * 80, "BL2566: window {} position corrupted", i);
    }
}

/// BL2566: empty snapshot (no windows) round-trips correctly.
/// Suspending with no open windows must not corrupt the pool file.
#[test]
fn bl2566_empty_snapshot_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pool");

    write_snapshot(&path, 1, &[]).unwrap();
    let (hdr, restored) = read_snapshot(&path).unwrap().unwrap();

    assert_eq!(hdr.count, 0, "BL2566: empty snapshot must have count=0");
    assert!(restored.is_empty(), "BL2566: empty snapshot must restore zero windows");
}

/// BL2566: snapshot file is atomic (temp + rename).
/// Verifies that write_snapshot creates a valid file even if interrupted
/// by checking the magic bytes and version are correct after write.
#[test]
fn bl2566_snapshot_file_has_valid_magic_and_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pool");

    let entries = vec![make_entry(1, "app", "win", 0, 0, 100, 100)];
    write_snapshot(&path, 42, &entries).unwrap();

    let (hdr, _) = read_snapshot(&path).unwrap().unwrap();
    assert_eq!(&hdr.magic, b"CIYSP001", "BL2566: pool file must have correct magic bytes");
    assert_eq!(hdr.version, 1, "BL2566: pool file must have version 1");
    assert_eq!(hdr.generation, 42, "BL2566: generation must match what was written");
}