//! BL9778 (PC5, Claude Desktop open): the compositor spent 12-45 % CPU. Every commit of the Xwayland window converted the
//! whole 2400 x 1472 buffer although Claude damaged a 14 x 14 spinner (measured with X DAMAGE: 11.7 rects/s, mean 20 rows),
//! wrote an INFO line per commit, and the window's id was an expired surface-pool placeholder whose server-side state the
//! expiry left behind.
use super::server::{self, damage_only_rows};
use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

/// Xwayland's damage is honoured across its rotating buffers; another client's new buffer is still read whole.
#[test]
fn bl9778_an_xwayland_commit_converts_only_its_damaged_rows() {
    // Claude's spinner: rows 641..655 of 1472, committed in the next of Xwayland's buffers
    assert_eq!(damage_only_rows(false, true, Some((641, 655)), 1472), Some((641, 655)));
    // the same buffer again (BL2718), any client
    assert_eq!(damage_only_rows(true, false, Some((10, 20)), 100), Some((10, 20)));
    // BL73: a fresh buffer of a Wayland client (Firefox) is read whole
    assert_eq!(damage_only_rows(false, false, Some((10, 20)), 100), None);
    // no damage given: the whole buffer
    assert_eq!(damage_only_rows(false, true, None, 1472), None);
    // damage past the buffer is clamped
    assert_eq!(damage_only_rows(false, true, Some((-5, 4000)), 1472), Some((0, 1472)));
    // 20 of 1472 rows: what a spinner frame now costs, ~1.4 % of a full conversion
    let (a, b) = damage_only_rows(false, true, Some((641, 661)), 1472).unwrap();
    assert!(((b - a) as f64 / 1472.0) < 0.02);
}

/// An expired placeholder takes its server-side state with it, so the next window given its id starts clean.
#[test]
fn bl9778_an_expired_placeholder_leaves_nothing_for_the_window_that_reuses_its_id() {
    let config = OutputConfig { name: "HEADLESS-1".into(), physical_size: (320, 240), scale: 1.0, refresh_hz: 60, ..Default::default() };
    let mut state = CompositorState::new(config.clone());
    let mut display = server::WaylandDisplay::new(&config).unwrap();
    let id = WindowId(4294967302);
    crate::windows::add_window(&mut state, id, "Claude".into(), Rect { x: 0, y: 0, width: 1200, height: 736 }, "com.anthropic.Claude".into());
    state.windows.get_mut(&id).unwrap().placeholder_created_at = Some(std::time::Instant::now() - std::time::Duration::from_secs(6));
    display.state.window_buffer_sizes.insert(id, (2400, 1472, 2));
    display.state.pending_app_ids.insert(id, "com.slack.Slack".into());
    state.commit_counts.insert(id, 41);
    display.drain_pending_buffers(&mut state);
    assert!(!state.windows.contains_key(&id), "the placeholder expired");
    assert!(!display.state.window_buffer_sizes.contains_key(&id), "a stale buffer size would make the next window's first commit partial");
    assert!(!display.state.pending_app_ids.contains_key(&id), "a stale app id would name the next window");
    assert!(!state.commit_counts.contains_key(&id));
}

/// The BL5173 ghost-rect diagnostic reports a surface at a rect once, not every frame.
#[test]
fn bl9778_the_ghost_rect_diagnostic_reports_once_per_surface_and_rect() {
    assert!(crate::gpu::bl5173_first_report(977_001, (1800, 24, 760, 396)));
    for _ in 0..100 {
        assert!(!crate::gpu::bl5173_first_report(977_001, (1800, 24, 760, 396)));
    }
    assert!(crate::gpu::bl5173_first_report(977_001, (1800, 24, 760, 420)), "a new rect is a new clue");
}

/// BL9778 (loop 102): Claude Desktop redrew a 471 x 296 part of its 2560 px wide window 31 times a second and the GPU
/// composed the whole 2560 px row band again each time (650k px a frame for 139k changed). The commit's damaged columns
/// now reach the GPU's damage with its rows.
#[test]
fn bl9778_the_damaged_columns_narrow_the_gpu_damage() {
    use super::server::damage_cols_in;
    assert_eq!(damage_cols_in(Some((700, 1171)), 2560), Some((700, 1171)));
    assert_eq!(damage_cols_in(Some((-10, 9000)), 2560), None, "the whole width is no narrowing");
    assert_eq!(damage_cols_in(Some((50, 50)), 2560), None, "an empty span is unknown, not nothing");
    assert_eq!(damage_cols_in(None, 2560), None);

    let cb = crate::state::ClientBufferPixels { width: 2560, height: 1488, scale: 1, pixels: Vec::new() };
    let at = Rect { x: 0, y: 56, width: 2560, height: 1488 };
    let band = crate::gpu::layers::client_part(Some(&cb), Some((921, 1217)), None, at, 1).unwrap();
    let part = crate::gpu::layers::client_part(Some(&cb), Some((921, 1217)), Some((700, 1171)), at, 1).unwrap();
    assert!(band.width >= 2560, "rows alone: the whole band");
    assert!(part.width <= 471 + 2 && part.x >= 699, "with the columns: just the part that changed ({part:?})");
    let (a, b) = (band.width as u64 * band.height as u64, part.width as u64 * part.height as u64);
    assert!(b * 5 <= a, "about a fifth of the pixels composed ({b} vs {a})");
}

/// The column span belongs to one commit: a later commit (full, or of other columns) is never narrowed by it.
#[test]
fn bl9778_a_stale_column_span_is_ignored() {
    let mut state = CompositorState::new(OutputConfig::default());
    let id = WindowId(4242);
    state.client_cols.insert(id, (7, (10, 20)));
    let seq_now = 8u64;
    assert!(state.client_cols.get(&id).filter(|(s, _)| *s == seq_now).is_none());
    assert_eq!(state.client_cols.get(&id).filter(|(s, _)| *s == 7).map(|c| c.1), Some((10, 20)));
}

/// BL9778: the 2 s hotplug scan read eDP-1's EDID from sysfs each time (26 reads in 600 log lines); it is read once and
/// again only after a DRM uevent or an unplug.
#[test]
fn bl9778_the_edid_is_read_once_per_connector_until_a_hotplug() {
    use crate::backend::edid_cache;
    let reads = std::cell::Cell::new(0);
    let read = || { reads.set(reads.get() + 1); vec![7u8; 256] };
    let name = "eDP-bl9778";
    for _ in 0..5 {
        assert_eq!(edid_cache::get_or_read(9778, name, read).len(), 256);
    }
    assert_eq!(reads.get(), 1, "five scans, one read");
    edid_cache::forget(name);
    edid_cache::get_or_read(9778, name, read);
    assert_eq!(reads.get(), 2, "read again after the unplug");
    // a connector without an EDID is asked again next time
    let empty = std::cell::Cell::new(0);
    for _ in 0..3 {
        edid_cache::get_or_read(9779, "DP-bl9778", || { empty.set(empty.get() + 1); Vec::new() });
    }
    assert_eq!(empty.get(), 3);
}

/// BL9778 (perf): the commit converted the whole width of the damaged rows (bgra_to_rgba 19 % of the compositor); now the
/// damaged columns only, merged into the window's pixels in place.
#[test]
fn bl9778_a_partial_buffer_of_some_columns_merges_into_just_those() {
    use super::server::merge_partial;
    let (w, h) = (8u32, 4u32);
    let mut dst = vec![0u8; (w * h * 4) as usize];
    // rows 1..3, columns 2..5: 3 px x 2 rows, all 9
    let src = vec![9u8; 3 * 4 * 2];
    assert!(merge_partial(&mut dst, w, (1, 3), Some((2, 5)), &src));
    for y in 0..h {
        for x in 0..w {
            let inside = (1..3).contains(&y) && (2..5).contains(&x);
            let p = &dst[((y * w + x) * 4) as usize..][..4];
            assert_eq!(p == [9, 9, 9, 9], inside, "pixel ({x},{y})");
        }
    }
    // a size that does not match is refused, nothing written
    let before = dst.clone();
    assert!(!merge_partial(&mut dst, w, (1, 3), Some((2, 5)), &src[..20]));
    assert!(!merge_partial(&mut dst, w, (1, 3), Some((2, 9)), &src));
    assert_eq!(dst, before);
    // whole rows as before
    assert!(merge_partial(&mut dst, w, (0, 1), None, &vec![5u8; (w * 4) as usize]));
    assert_eq!(&dst[..4], &[5, 5, 5, 5]);
}
