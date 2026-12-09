//! BL4895 (ux/files-preview-density): the preview pane's PDF first page and audio/video metadata,
//! the density switch (Compact) reaching the grid and column views, and the per-folder memory of
//! the view mode and density. Everything is checked against the real shipped code paths.

// --- density: the grid shrinks under the Compact switch -------------------------------

#[test]
fn bl4895_grid_cards_shrink_with_compact_density() {
    crate::view::set_compact(false);
    let (w, h, i) = (crate::view::grid_card_w(), crate::view::grid_card_h(), crate::view::grid_icon());
    crate::view::set_compact(true);
    let (cw, ch, ci) = (crate::view::grid_card_w(), crate::view::grid_card_h(), crate::view::grid_icon());
    crate::view::set_compact(false);
    assert!(cw < w, "compact grid card is narrower ({cw} < {w})");
    assert!(ch < h, "compact grid card is shorter ({ch} < {h})");
    assert!(ci < i, "compact grid icon is smaller ({ci} < {i})");
}

// --- density: the column view's rows tighten ------------------------------------------

#[test]
fn bl4895_column_rows_hit_at_the_compact_pitch() {
    // The hit test runs at the live density, so the compact pitch is what answers a click.
    let mut b = crate::columns::ColumnBrowser::new();
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.txt"), "x").unwrap();
    std::fs::write(root.path().join("b.txt"), "x").unwrap();
    std::fs::write(root.path().join("c.txt"), "x").unwrap();
    b.reset(root.path(), false, None);
    crate::view::set_compact(true);
    // 24 px pitch: row 0 sits inside the first 24 px of content.
    let hit = b.hit(10, 10, 900, 300);
    crate::view::set_compact(false);
    assert!(hit.is_some(), "a click inside the compact row hits it");
}

// --- per-folder memory: view mode and density ------------------------------------------

#[test]
fn bl4895_view_and_density_remembered_per_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let dir_a = tmp.path().join("dir_a");
    let dir_b = tmp.path().join("dir_b");
    std::fs::create_dir(&dir_a).unwrap();
    std::fs::create_dir(&dir_b).unwrap();
    std::fs::write(dir_a.join("f.txt"), "").unwrap();
    std::fs::write(dir_b.join("g.txt"), "").unwrap();

    let mut model = crate::model::FileModel::new();
    model.navigate_to(dir_a.to_str().unwrap());
    model.note_view_state(crate::state::PersistedViewMode::Grid, true);

    // dir_b has no memory: nothing pending to restore.
    model.navigate_to(dir_b.to_str().unwrap());
    let pending = model.pending_view_restore();
    assert_eq!(pending, Some((None, None)), "a folder with no memory leaves the current view alone");
    model.clear_pending_view_restore();

    // Back to dir_a: its grid + compact come back.
    model.navigate_to(dir_a.to_str().unwrap());
    let pending = model.pending_view_restore().expect("dir_a remembers its view");
    assert_eq!(pending.0, Some(crate::state::PersistedViewMode::Grid), "dir_a's view mode is restored");
    assert_eq!(pending.1, Some(true), "dir_a's compact density is restored");
    model.clear_pending_view_restore();
}

#[test]
fn bl4895_note_view_state_fresh_folder_after_navigate() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    let mut model = crate::model::FileModel::new();
    model.navigate_to(dir.to_str().unwrap());
    model.clear_pending_view_restore();
    model.note_view_state(crate::state::PersistedViewMode::Column, false);
    // Leaving and returning restores column + comfortable.
    let other = tmp.path().join("e");
    std::fs::create_dir(&other).unwrap();
    model.navigate_to(other.to_str().unwrap());
    model.clear_pending_view_restore();
    model.navigate_to(dir.to_str().unwrap());
    let pending = model.pending_view_restore().expect("the folder's own state");
    assert_eq!(pending.0, Some(crate::state::PersistedViewMode::Column));
    assert_eq!(pending.1, Some(false));
}

// --- preview pane: media metadata rows from ffprobe ------------------------------------

#[test]
fn bl4895_media_metadata_reads_duration_and_streams() {
    // A tiny wav: a real container ffprobe can read, written to a temp file.
    let tmp = tempfile::tempdir().unwrap();
    let wav = tmp.path().join("tone.wav");
    std::fs::write(&wav, tiny_wav()).unwrap();
    let meta = crate::preview::media_metadata_for_test(&wav);
    assert!(!meta.lines.is_empty(), "ffprobe reads the wav's metadata: {:?}", meta.lines);
    assert!(meta.lines[0].starts_with("Duration "), "duration is the first line: {:?}", meta.lines);
    assert!(meta.rows.iter().any(|(l, _)| l == "Duration"), "a Duration row goes under the preview");
}

/// A 0.2 s 8 kHz mono 8-bit PCM wav so ffprobe has a real container to read.
fn tiny_wav() -> Vec<u8> {
    let sample_rate = 8000u32;
    let n = (sample_rate / 5) as usize; // 0.2 s
    let data_len = n as u32;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&sample_rate.to_le_bytes());
    b.extend_from_slice(&sample_rate.to_le_bytes()); // byte rate
    b.extend_from_slice(&1u16.to_le_bytes()); // block align
    b.extend_from_slice(&8u16.to_le_bytes()); // bits
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    b.extend((0..n).map(|i| (i * 79 % 255) as u8));
    b
}

// --- preview pane: the PDF first page comes back from the confined worker ---------------

#[test]
fn bl4895_pdf_first_page_rasterised_in_the_confined_worker() {
    let tmp = tempfile::tempdir().unwrap();
    let pdf = tmp.path().join("doc.pdf");
    std::fs::write(&pdf, tiny_pdf()).unwrap();
    let got = crate::preview::pdf_first_page_for_test(&pdf);
    let (w, h, rgb) = got.expect("a valid PDF's first page is rasterised");
    assert!(w > 0 && h > 0, "real dimensions {w} x {h}");
    assert_eq!(rgb.len(), (w * h * 3) as usize, "RGB8 pixels");
    // An invalid file gives no picture.
    let bad = tmp.path().join("bad.pdf");
    std::fs::write(&bad, b"not a pdf at all").unwrap();
    assert!(crate::preview::pdf_first_page_for_test(&bad).is_none(), "a non-PDF gets no picture");
}

fn tiny_pdf() -> Vec<u8> {
    // The same minimal one-page PDF the worker's own tests use.
    b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] >> endobj\nxref\n0 4\ntrailer << /Size 4 /Root 1 0 R >>\n%%EOF\n".to_vec()
}

// --- duration formatting ---------------------------------------------------------------

#[test]
fn bl4895_media_duration_formats_like_the_badge() {
    use std::time::Duration;
    assert_eq!(crate::preview::format_media_duration_for_test(Duration::from_secs(45)), "0:45");
    assert_eq!(crate::preview::format_media_duration_for_test(Duration::from_secs(61)), "1:01");
    assert_eq!(crate::preview::format_media_duration_for_test(Duration::from_secs(3661)), "1:01:01");
}
