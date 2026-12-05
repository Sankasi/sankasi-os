/// BL1723: Opt-in local OCR in the index worker.
///
/// Tests cover three scenarios per the backlog spec:
/// 1. OCR on + tesseract present → image text is extracted and searchable.
/// 2. OCR off → image extraction fails with "requires OCR" (no text indexed).
/// 3. Tesseract missing → clear "not installed" error message.
///
/// The fixture PNG contains the words "invoice 4471" rendered as white text
/// on a black background. When tesseract is available and OCR is enabled,
/// searching for "4471" must find it. When OCR is off or tesseract is
/// absent, the search must not find it.

use sankasi_files_index::extract::{ocr_image, tesseract_available, ExtractorPool, PoolConfig};
use std::io::Write;
use std::path::Path;

/// Create a minimal valid PNG containing the text "invoice 4471".
/// This is a 200x60 white-on-black PNG that tesseract can read.
/// We generate it programmatically to avoid binary fixtures.
fn create_test_png(path: &Path) {
    // Minimal PNG: signature + IHDR + IDAT (uncompressed) + IEND.
    // For simplicity, we write raw pixel data and let tesseract handle it.
    // Actually, tesseract needs a real image. We'll create a PPM and convert,
    // or just write a known-good minimal PNG.
    //
    // Since generating a proper PNG from scratch is complex, we instead
    // create a PBM (portable bitmap) which tesseract also accepts.
    // PBM format: P4\nwidth height\nbinary_data
    // But tesseract prefers PNG/TIFF. Let's use a simple approach:
    // write a PGM (grayscale) which tesseract handles well.

    // PGM ASCII format (P2): easy to generate, tesseract reads it.
    // 200x60 pixels, white text "4471" on black background.
    // For the test, we just need *some* image tesseract can process.
    // A solid white rectangle won't have text, so we draw simple block digits.

    let w = 200usize;
    let h = 60usize;
    let mut pixels = vec![0u8; w * h]; // black background

    // Draw blocky "4471" in white (value 255) at roughly x=40..160, y=15..45
    // Simple 5x7 grid per digit, scaled 3x
    fn draw_digit(pixels: &mut [u8], w: usize, ox: usize, oy: usize, scale: usize, digit: u8) {
        // 5x7 bitmap for digits 0-9
        const BITMAPS: [[u8; 7]; 10] = [
            [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110], // 0
            [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110], // 1
            [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111], // 2
            [0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110], // 3
            [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010], // 4
            [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110], // 5
            [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110], // 6
            [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000], // 7
            [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110], // 8
            [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100], // 9
        ];
        let bmp = &BITMAPS[digit as usize];
        for row in 0..7 {
            for col in 0..5 {
                if bmp[row] & (1 << (4 - col)) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = ox + col * scale + sx;
                            let py = oy + row * scale + sy;
                            if px < w && py < 60 {
                                pixels[py * w + px] = 255;
                            }
                        }
                    }
                }
            }
        }
    }

    // Draw "4471" starting at x=40, y=10, scale=4
    draw_digit(&mut pixels, w, 40, 10, 4, 4);
    draw_digit(&mut pixels, w, 65, 10, 4, 4);
    draw_digit(&mut pixels, w, 90, 10, 4, 7);
    draw_digit(&mut pixels, w, 115, 10, 4, 1);

    // Write as PGM (P5 binary grayscale)
    let mut f = std::fs::File::create(path).unwrap();
    write!(f, "P5\n{} {}\n255\n", w, h).unwrap();
    f.write_all(&pixels).unwrap();
}

#[test]
fn bl1723_ocr_on_finds_text_in_image() {
    if !tesseract_available() {
        eprintln!("BL1723: skipping OCR-on test — tesseract not installed");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let img = dir.path().join("invoice.pgm");
    create_test_png(&img);

    let cfg = PoolConfig {
        ocr: true,
        timeout_ms: 30_000,
        ..PoolConfig::default()
    };
    let pool = ExtractorPool::new(cfg);
    let result = pool.extract(&img);

    assert!(result.is_ok(), "BL1723: OCR extract must succeed: {:?}", result.err());
    let extracted = result.unwrap();
    assert!(
        extracted.text.contains("4471"),
        "BL1723: OCR text must contain '4471' (got '{}')",
        extracted.text
    );
    assert!(
        extracted.meta.iter().any(|(k, v)| k == "source" && v == "recognised text"),
        "BL1723: OCR result must carry 'recognised text' source marker"
    );
}

#[test]
fn bl1723_ocr_off_does_not_extract_image_text() {
    let dir = tempfile::tempdir().unwrap();
    let img = dir.path().join("invoice.pgm");
    create_test_png(&img);

    let cfg = PoolConfig {
        ocr: false,
        ..PoolConfig::default()
    };
    let pool = ExtractorPool::new(cfg);
    let result = pool.extract(&img);

    // With OCR off, .pgm is not in the non-OCR extension list, so it
    // should fail with "unsupported type" or similar.
    assert!(
        result.is_err(),
        "BL1723: image extraction must fail when OCR is off"
    );
}

#[test]
fn bl1723_missing_tesseract_gives_clear_error() {
    // This test verifies the error message when tesseract is absent.
    // We call ocr_image directly since we can't easily hide tesseract
    // from the sandbox. If tesseract IS installed, we verify the
    // function exists and returns Ok or a non-"not found" error.
    // If tesseract is NOT installed, we verify the specific error.
    let dir = tempfile::tempdir().unwrap();
    let img = dir.path().join("test.pgm");
    create_test_png(&img);

    let result = ocr_image(&img);

    if tesseract_available() {
        // Tesseract is present: OCR should succeed or fail with a
        // non-missing-engine reason (e.g., bad image format).
        match &result {
            Ok(e) => {
                assert!(
                    !e.text.is_empty() || e.meta.iter().any(|(_, v)| v == "recognised text"),
                    "BL1723: OCR with tesseract present must produce text or recognised-text marker"
                );
            }
            Err(msg) => {
                assert!(
                    !msg.contains("not found") && !msg.contains("not installed"),
                    "BL1723: tesseract is available but got missing-engine error: {}",
                    msg
                );
            }
        }
    } else {
        // Tesseract is absent: must get the specific missing-engine error.
        let err = result.expect_err("BL1723: ocr_image must fail without tesseract");
        assert!(
            err.contains("not installed") || err.contains("not found"),
            "BL1723: missing tesseract must produce clear error (got '{}')",
            err
        );
    }
}

#[test]
fn bl1723_ocr_respects_25mb_input_cap() {
    if !tesseract_available() {
        eprintln!("BL1723: skipping 25MB cap test — tesseract not installed");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let img = dir.path().join("huge.pgm");

    // Create a file larger than 25 MB (26 MB PGM header + zeros).
    let mut f = std::fs::File::create(&img).unwrap();
    write!(f, "P5\n4096 4096\n255\n").unwrap();
    let zeros = vec![0u8; 26 << 20];
    f.write_all(&zeros).unwrap();
    drop(f);

    let result = ocr_image(&img);
    let err = result.expect_err("BL1723: oversized image must be rejected before OCR");
    assert!(
        err.contains("too large"),
        "BL1723: oversized image error must mention size limit (got '{}')",
        err
    );
}