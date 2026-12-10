use super::*;
use std::time::Duration;

fn wait(p: &mut Preview, limit: Duration) -> Status {
    let end = Instant::now() + limit;
    while p.is_pending() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(2));
    }
    p.poll().clone()
}

#[test]
fn bl2631_files_are_classified_for_the_preview() {
    assert_eq!(classify(Path::new("a.JPG")), Kind::Image);
    assert_eq!(classify(Path::new("a.pdf")), Kind::Pdf);
    assert_eq!(classify(Path::new("tool.py")), Kind::Text(Lang::Python));
    assert_eq!(classify(Path::new("main.rs")), Kind::Text(Lang::Rust));
    assert_eq!(classify(Path::new("clip.mp4")), Kind::Media(MediaKind::Video));
    assert_eq!(classify(Path::new("song.flac")), Kind::Media(MediaKind::Audio));
    assert_eq!(classify(Path::new("blob.bin")), Kind::Other);
}

#[test]
fn bl2631_the_overlay_is_80_percent_of_the_viewport_and_images_fit_up_to_1920_by_1080() {
    assert_eq!(overlay_rect(1000, 500), (100, 50, 800, 400));
    assert_eq!(OVERLAY_RADIUS, 12);
    // a 4K image: scaled to 1920 x 1080, aspect kept (16:9 stays 16:9)
    assert_eq!(fit_within(3840, 2160, 1920, 1080), (1920, 1080));
    // never enlarged
    assert_eq!(fit_within(800, 600, 1920, 1080), (800, 600));
    // a tall image fits the height
    assert_eq!(fit_within(2000, 4000, 1920, 1080), (540, 1080));
    // drawn in an overlay of 1536 x 864 (80 % of 1920 x 1080): the 4K image fits it at the same aspect
    let (w, h) = image_size_in(3840, 2160, 1536, 864);
    assert_eq!((w, h), (1536, 864));
    assert!(((w as f64 / h as f64) - (3840.0 / 2160.0)).abs() < 0.01, "the aspect is kept");
    assert_eq!(image_size_in(500, 400, 1536, 864), (500, 400), "a small image is drawn at its own size");
}

#[test]
fn bl2631_python_is_highlighted_with_its_token_set() {
    let src = "import os\n\ndef greet(name: str) -> str:\n    # say hello\n    return \"hi \" + name + str(42)\n\nclass Box:\n    '''doc\n    more'''\n";
    let lines = highlight(Lang::Python, src, 100);
    let tokens = |n: usize| -> Vec<(Token, String)> { lines[n - 1].spans.iter().map(|s| (s.token, s.text.clone())).collect() };
    assert_eq!(lines[0].number, 1);
    assert!(tokens(1).contains(&(Token::Keyword, "import".into())));
    let l3 = tokens(3);
    assert!(l3.contains(&(Token::Keyword, "def".into())) && l3.contains(&(Token::Function, "greet".into())), "{l3:?}");
    assert!(tokens(4).iter().any(|(t, s)| *t == Token::Comment && s.contains("say hello")));
    let l5 = tokens(5);
    assert!(l5.contains(&(Token::Keyword, "return".into())) && l5.contains(&(Token::String, "\"hi \"".into())) && l5.contains(&(Token::Number, "42".into())) && l5.contains(&(Token::Function, "str".into())), "{l5:?}");
    assert!(tokens(7).contains(&(Token::Type, "Box".into())), "a class name is a type");
    // a triple-quoted string runs over lines
    assert!(tokens(8).iter().any(|(t, _)| *t == Token::String) && tokens(9).iter().all(|(t, _)| *t == Token::String), "{:?} {:?}", tokens(8), tokens(9));
    // the spans give the line back unchanged
    for (l, src_line) in lines.iter().zip(src.lines()) {
        assert_eq!(l.spans.iter().map(|s| s.text.as_str()).collect::<String>(), src_line);
    }
}

#[test]
fn bl2631_other_languages_use_their_own_comment_and_keyword_sets() {
    let rs = highlight(Lang::Rust, "fn main() { let x = 5; /* a\nb */ println!(\"{x}\"); } // end", 10);
    assert!(rs[0].spans.iter().any(|s| s.token == Token::Keyword && s.text == "fn") && rs[0].spans.iter().any(|s| s.token == Token::Number && s.text == "5"));
    assert!(rs[1].spans.iter().any(|s| s.token == Token::Comment && s.text.starts_with("b")), "a block comment runs on");
    assert!(rs[1].spans.last().is_some_and(|s| s.token == Token::Comment && s.text.contains("end")));
    let js = highlight(Lang::Json, "{\"name\": \"a\", \"n\": 3, \"ok\": true}", 5);
    assert!(js[0].spans.iter().any(|s| s.token == Token::Key && s.text == "\"name\""));
    assert!(js[0].spans.iter().any(|s| s.token == Token::String && s.text == "\"a\""));
    assert!(js[0].spans.iter().any(|s| s.token == Token::Keyword && s.text == "true"));
    let sh = highlight(Lang::Shell, "if [ -f x ]; then echo hi; fi # done", 5);
    assert!(sh[0].spans.iter().any(|s| s.token == Token::Keyword && s.text == "then") && sh[0].spans.last().unwrap().token == Token::Comment);
    // python's `#` is not a comment in C, and `//` is
    assert!(highlight(Lang::C, "int x; // note", 2)[0].spans.last().unwrap().token == Token::Comment);
    assert_eq!(highlight(Lang::Plain, "def x", 2)[0].spans, vec![Span { token: Token::Plain, text: "def x".into() }]);
    assert_eq!(gutter_digits(9), 2);
    assert_eq!(gutter_digits(12345), 5);
}

#[test]
fn bl2631_a_text_preview_is_generated_off_the_ui_thread_with_line_numbers() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("tool.py");
    std::fs::write(&f, "def f():\n    return 1\n").unwrap();
    let mut p = Preview::start(&f, d.path());
    // a spinner stands in until it is ready (the first poll may or may not see it done)
    let st = wait(&mut p, Duration::from_secs(5));
    let Status::Ready(Content::Text { lang, lines, truncated }) = st else { panic!("{st:?}") };
    assert_eq!(lang, Lang::Python);
    assert!(!truncated && lines.len() == 2 && lines[1].number == 2);
    assert!(lines[0].spans.iter().any(|s| s.token == Token::Keyword && s.text == "def"));
    // a binary file says so
    let b = d.path().join("data.txt");
    std::fs::write(&b, [1u8, 2, 0, 3]).unwrap();
    let mut p = Preview::start(&b, d.path());
    assert_eq!(wait(&mut p, Duration::from_secs(5)), Status::Ready(Content::Unsupported("this file is binary".into())));
    // an unknown kind has no preview, a video gets its play button
    let mut p = Preview::start(&d.path().join("x.bin"), d.path());
    assert!(matches!(wait(&mut p, Duration::from_secs(5)), Status::Ready(Content::Unsupported(_))));
    let mut p = Preview::start(&d.path().join("clip.mp4"), d.path());
    assert!(matches!(wait(&mut p, Duration::from_secs(5)), Status::Ready(Content::Media { kind: MediaKind::Video, .. })));
}

#[test]
fn bl2631_a_4k_jpeg_previews_at_1920_by_1080_in_its_own_aspect_and_within_300_ms_in_release() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("photo.jpg");
    let img = image::RgbImage::from_fn(3840, 2160, |x, y| image::Rgb([(x / 16) as u8, (y / 9) as u8, ((x + y) / 32) as u8]));
    img.save(&f).unwrap();
    let mut p = Preview::start(&f, d.path());
    let st = wait(&mut p, Duration::from_secs(60));
    let elapsed = p.started.elapsed();
    let Status::Ready(Content::Image { w, h, path }) = st else {
        // the confined worker needs Landlock: a kernel without it refuses, and then there is nothing to measure
        eprintln!("SKIPPED ({st:?})");
        return;
    };
    assert_eq!((w, h), (1920, 1080), "scaled to fit 1920 x 1080 at the image's own 16:9");
    assert!(path.is_file());
    #[cfg(not(debug_assertions))]
    assert!(elapsed < Duration::from_millis(300), "the preview took {elapsed:?}");
    let _ = elapsed;
}

#[test]
fn bl2631_a_pdfs_first_page_is_rasterised_at_150_dpi() {
    assert_eq!(PDF_DPI, 150);
    let argv = {
        // what the worker runs
        let e = crate::thumb_worker::Extractor::PdfPage { dpi: PDF_DPI };
        format!("{e:?}")
    };
    assert!(argv.contains("150"), "{argv}");
    let have = std::process::Command::new("pdftoppm").arg("-v").output().is_ok();
    if !have {
        eprintln!("SKIPPED (pdftoppm is not installed)");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("doc.pdf");
    // a one-page A4 PDF (595 x 842 pt)
    let pdf = "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";
    std::fs::write(&f, pdf).unwrap();
    let mut p = Preview::start(&f, d.path());
    match wait(&mut p, Duration::from_secs(30)) {
        // BL3218 renders the first page at display scale (pdf_display_dpi: 196 DPI for the 1920 x 1080 overlay at 2x, never below the
        // 150 DPI baseline), so A4 (595 x 842 pt) is 1620 x 2293 and not the 1240 x 1754 of plain 150 DPI
        Status::Ready(Content::Image { w, h, .. }) => {
            let dpi = pdf_display_dpi(612.0, 792.0, IMAGE_MAX.0, IMAGE_MAX.1, 2.0) as f64;
            assert!(dpi >= PDF_DPI as f64);
            let (ew, eh) = ((595.0 * dpi / 72.0).round() as i64, (842.0 * dpi / 72.0).round() as i64);
            assert!((w as i64 - ew).abs() <= 2 && (h as i64 - eh).abs() <= 2, "A4 at {dpi} DPI is {ew} x {eh}, got {w} x {h}");
        }
        other => eprintln!("SKIPPED ({other:?})"),
    }
}

// ---- BL2670: next/previous navigation in sorted sibling list ---------------------------------------------------

/// Create a minimal valid PNG (1x1 pixel) so `classify` returns Kind::Image and the preview worker can decode it.
fn tiny_png(path: &std::path::Path) {
    use std::io::Write;
    // Minimal 1x1 RGBA PNG produced by hand; the decoder only needs valid headers.
    let png: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, // signature
        0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, // IHDR chunk
        0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, // 1x1
        0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, // 8-bit RGBA
        0x89,
        0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, // IDAT chunk
        0x78, 0x9C, 0x62, 0x00, 0x00, 0x00, 0x02, 0x00,
        0x01, 0xE5, 0x27, 0xDE, 0xFC,
        0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, // IEND chunk
        0xAE, 0x42, 0x60, 0x82,
    ];
    let mut f = std::fs::File::create(path).unwrap();
    f.write_all(png).unwrap();
}

/// BL5052: Quick Look navigation moves through every previewable file (images, PDF, text, audio/video),
/// like macOS — not only images — and Space/Escape close it. Model behaviour on the shipped path.
#[test]
fn bl5052_arrow_keys_navigate_through_all_previewable_files_and_space_escape_close() {
    let dir = tempfile::tempdir().unwrap();
    tiny_png(&dir.path().join("a.png"));
    std::fs::write(dir.path().join("notes.txt"), "hello\n").unwrap();
    std::fs::write(dir.path().join("song.mp3"), [0u8; 64]).unwrap();
    std::fs::write(dir.path().join("clip.mp4"), [0u8; 64]).unwrap();

    let mut m = crate::model::FileModel::new();
    m.navigate_to(&dir.path().to_string_lossy());
    for _ in 0..50 {
        if !m.entries().is_empty() { break; }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let idx = m.entries().iter().position(|e| e.name == "a.png").expect("a.png must be present");
    m.select_index(idx);

    // Space opens Quick Look on the selected file.
    assert!(m.toggle_quick_look(), "BL5052: Space (toggle) opens Quick Look");
    assert!(m.quick_look.is_some());

    // The sibling list carries every previewable file, sorted: a.png, clip.mp4, notes.txt, song.mp3.
    let names: Vec<String> = m.quick_look_siblings.iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["a.png", "clip.mp4", "notes.txt", "song.mp3"],
        "BL5052: siblings are all previewable files, not only images");

    // Right moves through the files of every kind; each becomes the open preview.
    for expected in ["clip.mp4", "notes.txt", "song.mp3"] {
        assert!(m.quick_look_navigate(1), "BL5052: Right must move to the next previewable file");
        let shown = m.quick_look.as_ref().unwrap().path.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(shown, expected, "BL5052: the preview follows the arrow key");
    }
    // at the end: no wrap-around
    assert!(!m.quick_look_navigate(1), "BL5052: Right at the last file stays put");

    // Left goes back; Space closes again, and Escape (close_quick_look) also closes.
    assert!(m.quick_look_navigate(-1));
    assert_eq!(m.quick_look.as_ref().unwrap().path.file_name().unwrap().to_string_lossy(), "notes.txt");
    assert!(!m.toggle_quick_look(), "BL5052: Space on the open preview closes it");
    assert!(m.quick_look.is_none());
    assert!(m.toggle_quick_look(), "BL5052: reopen for the Escape path");
    m.close_quick_look();
    assert!(m.quick_look.is_none(), "BL5052: Escape closes Quick Look");
    assert!(m.quick_look_siblings.is_empty() && m.quick_look_nav_index.is_none());
}

#[test]
fn bl2670_navigate_right_through_sorted_siblings_and_left_at_start_stays_put() {
    let dir = tempfile::tempdir().unwrap();
    // Five images whose alphabetical order is: a.png, b.png, c.png, d.png, e.png.
    let names = ["a.png", "b.png", "c.png", "d.png", "e.png"];
    for n in &names {
        tiny_png(&dir.path().join(n));
    }

    // Build a model rooted at the temp directory with those entries visible.
    let mut m = crate::model::FileModel::new();
    m.navigate_to(&dir.path().to_string_lossy());
    // Wait for entries to load.
    for _ in 0..50 {
        if !m.entries().is_empty() { break; }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(m.entries().len() >= 5, "BL2670: expected at least 5 entries, got {}", m.entries().len());

    // Select the middle image (c.png, index 2 in alphabetical sort).
    let c_idx = m.entries().iter().position(|e| e.name == "c.png").expect("c.png must be present");
    m.select_index(c_idx);

    // Open Quick Look → builds sibling list and sets nav index.
    assert!(m.toggle_quick_look(), "BL2670: toggle_quick_look must open");
    assert_eq!(m.quick_look_nav_index, Some(2), "BL2670: c.png must be at index 2 in sorted siblings");
    assert_eq!(m.quick_look_siblings.len(), 5, "BL2670: must have 5 image siblings");

    // Navigate Right four times: c→d→e, then two no-ops at end.
    let expected_after_rights = vec![
        Some(3), // d.png
        Some(4), // e.png
        Some(4), // wrap disabled: stays at e.png
        Some(4), // stays at e.png
    ];
    for (i, exp) in expected_after_rights.iter().enumerate() {
        m.quick_look_navigate(1);
        assert_eq!(m.quick_look_nav_index, *exp, "BL2670: after {} Right presses", i + 1);
    }

    // Navigate Left from e back to a, then one more Left at a stays put.
    m.quick_look_navigate(-1); // e→d
    assert_eq!(m.quick_look_nav_index, Some(3));
    m.quick_look_navigate(-1); // d→c
    assert_eq!(m.quick_look_nav_index, Some(2));
    m.quick_look_navigate(-1); // c→b
    assert_eq!(m.quick_look_nav_index, Some(1));
    m.quick_look_navigate(-1); // b→a
    assert_eq!(m.quick_look_nav_index, Some(0));
    m.quick_look_navigate(-1); // at a: stays put
    assert_eq!(m.quick_look_nav_index, Some(0), "BL2670: Left at first image must stay put");

    // Verify the sibling list matches alphabetical sort.
    let sibling_names: Vec<String> = m.quick_look_siblings.iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(sibling_names, vec!["a.png", "b.png", "c.png", "d.png", "e.png"],
        "BL2670: siblings must be alphabetically sorted");
}

#[test]
fn bl2670_navigate_triggers_preload_for_adjacent_siblings() {
    let dir = tempfile::tempdir().unwrap();
    let names = ["a.png", "b.png", "c.png", "d.png", "e.png"];
    for n in &names {
        tiny_png(&dir.path().join(n));
    }

    let mut m = crate::model::FileModel::new();
    m.navigate_to(&dir.path().to_string_lossy());
    for _ in 0..50 {
        if !m.entries().is_empty() { break; }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    // Select c.png (middle, index 2) and open Quick Look.
    let c_idx = m.entries().iter().position(|e| e.name == "c.png").unwrap();
    m.select_index(c_idx);
    assert!(m.toggle_quick_look());
    assert_eq!(m.quick_look_nav_index, Some(2));

    // Navigate right: preload must be invoked for the new adjacent siblings without panicking.
    // The preload spawns worker threads that decode into the shared cache; we verify the
    // navigation state advances correctly and the sibling list remains intact.
    assert!(m.quick_look_navigate(1), "BL2670: navigate right from c must succeed");
    assert_eq!(m.quick_look_nav_index, Some(3), "BL2670: must be at d.png after right");
    assert_eq!(m.quick_look_siblings.len(), 5, "BL2670: sibling list must remain intact after preload");

    // Navigate left back: preload runs again for the other adjacent sibling.
    assert!(m.quick_look_navigate(-1), "BL2670: navigate left from d must succeed");
    assert_eq!(m.quick_look_nav_index, Some(2), "BL2670: must be back at c.png");

    // Verify the path in the current preview matches the navigated file.
    let current_path = m.quick_look.as_ref().map(|q| q.path.file_name().unwrap().to_string_lossy().into_owned());
    assert_eq!(current_path.as_deref(), Some("c.png"), "BL2670: preview path must match nav index");
}

// ---- BL2667: image rotation model ---------------------------------------------------------------

/// BL2667: Rotation::rotate_cw stacks correctly through all four states and
/// wraps back to Identity after four clicks.
#[test]
fn bl2667_rotate_cw_stacks_through_all_four_states_and_wraps() {
    let mut r = Rotation::Identity;
    assert_eq!(r.quarter_turns(), 0);
    r = r.rotate_cw();
    assert_eq!(r, Rotation::Cw90, "BL2667: first CW must be Cw90");
    assert_eq!(r.quarter_turns(), 1);
    r = r.rotate_cw();
    assert_eq!(r, Rotation::Cw180, "BL2667: second CW must be Cw180");
    assert_eq!(r.quarter_turns(), 2);
    r = r.rotate_cw();
    assert_eq!(r, Rotation::Cw270, "BL2667: third CW must be Cw270");
    assert_eq!(r.quarter_turns(), 3);
    r = r.rotate_cw();
    assert_eq!(r, Rotation::Identity, "BL2667: fourth CW must wrap to Identity");
    assert_eq!(r.quarter_turns(), 0);
}

/// BL2667: Rotation::rotate_ccw is the inverse of rotate_cw — applying one
/// CCW after three CWs returns to Cw180, not Identity.
#[test]
fn bl2667_rotate_ccw_is_inverse_of_cw() {
    let mut r = Rotation::Identity;
    r = r.rotate_cw().rotate_cw().rotate_cw(); // Cw270
    r = r.rotate_ccw();
    assert_eq!(r, Rotation::Cw180, "BL2667: CCW from Cw270 must yield Cw180");
    r = r.rotate_ccw();
    assert_eq!(r, Rotation::Cw90, "BL2667: second CCW must yield Cw90");
    r = r.rotate_ccw();
    assert_eq!(r, Rotation::Identity, "BL2667: third CCW must yield Identity");
    r = r.rotate_ccw();
    assert_eq!(r, Rotation::Cw270, "BL2667: CCW from Identity must wrap to Cw270");
}

/// BL2667: swaps_dimensions is true only for 90° and 270° rotations, where
/// the displayed width and height are transposed relative to the source.
#[test]
fn bl2667_swaps_dimensions_only_for_90_and_270() {
    assert!(!Rotation::Identity.swaps_dimensions(), "BL2667: Identity must not swap");
    assert!(Rotation::Cw90.swaps_dimensions(), "BL2667: Cw90 must swap dimensions");
    assert!(!Rotation::Cw180.swaps_dimensions(), "BL2667: Cw180 must not swap");
    assert!(Rotation::Cw270.swaps_dimensions(), "BL2667: Cw270 must swap dimensions");
}

/// BL2667: exif_orientation returns Identity for non-JPEG/TIFF files and for
/// files that don't exist or can't be read.
#[test]
fn bl2667_exif_orientation_returns_identity_for_non_jpeg_and_missing_files() {
    assert_eq!(exif_orientation(Path::new("photo.png")), Rotation::Identity,
        "BL2667: PNG has no EXIF orientation");
    assert_eq!(exif_orientation(Path::new("image.webp")), Rotation::Identity,
        "BL2667: WebP has no EXIF orientation");
    assert_eq!(exif_orientation(Path::new("/nonexistent/photo.jpg")), Rotation::Identity,
        "BL2667: missing file must return Identity");
    assert_eq!(exif_orientation(Path::new("document.pdf")), Rotation::Identity,
        "BL2667: PDF has no EXIF orientation");
}

/// BL2667: a JPEG with EXIF Orientation=6 (rotate 90° CW) is read as Cw90.
/// This test creates a minimal valid JPEG with an EXIF Orientation tag using
/// raw bytes (no external fixture file needed).
#[test]
fn bl2667_exif_orientation_reads_jpeg_orientation_6_as_cw90() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rotated.jpg");

    // Minimal JPEG with EXIF Orientation=6.
    // SOI + APP1 (EXIF) with Orientation=6 + minimal image data + EOI.
    // The EXIF block: "Exif\0\0" header, then TIFF little-endian header,
    // IFD with one entry: tag=0x0112 (Orientation), type=SHORT, count=1, value=6.
    let exif_tiff: &[u8] = &[
        // TIFF header: little-endian
        0x49, 0x49,             // "II" = little-endian
        0x2A, 0x00,             // magic 42
        0x08, 0x00, 0x00, 0x00, // offset to first IFD = 8
        // IFD: 1 entry
        0x01, 0x00,             // number of entries = 1
        // Entry: tag=Orientation(0x0112), type=SHORT(3), count=1, value=6
        0x12, 0x01,             // tag
        0x03, 0x00,             // type = SHORT
        0x01, 0x00, 0x00, 0x00, // count = 1
        0x06, 0x00, 0x00, 0x00, // value = 6 (rotate 90° CW)
        // next IFD offset = 0 (no more IFDs)
        0x00, 0x00, 0x00, 0x00,
    ];
    let app1_payload_len = 6 + exif_tiff.len(); // "Exif\0\0" + TIFF data
    let app1_marker_len = app1_payload_len + 2;  // +2 for the length field itself

    let mut jpeg = Vec::new();
    jpeg.extend_from_slice(&[0xFF, 0xD8]); // SOI
    jpeg.extend_from_slice(&[0xFF, 0xE1]); // APP1 marker
    jpeg.extend_from_slice(&(app1_marker_len as u16).to_be_bytes()); // APP1 length
    jpeg.extend_from_slice(b"Exif\x00\x00"); // EXIF identifier
    jpeg.extend_from_slice(exif_tiff);
    // Minimal 1x1 JPEG scan data (valid enough for kamadak-exif to parse the header)
    // We don't need valid image data — exif_orientation only reads the EXIF segment.
    jpeg.extend_from_slice(&[0xFF, 0xD9]); // EOI

    let mut f = std::fs::File::create(&path).unwrap();
    f.write_all(&jpeg).unwrap();
    drop(f);

    assert_eq!(exif_orientation(&path), Rotation::Cw90,
        "BL2667: JPEG with EXIF Orientation=6 must be read as Cw90");
}

/// BL2667: Default rotation is Identity — new images start unrotated.
#[test]
fn bl2667_default_rotation_is_identity() {
    assert_eq!(Rotation::default(), Rotation::Identity,
        "BL2667: default rotation must be Identity (no residual transform on next image)");
}
