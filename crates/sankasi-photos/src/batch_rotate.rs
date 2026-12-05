//! BL3454: Lossless JPEG batch rotate with metadata preservation.
//!
//! Rotates JPEG files by updating the EXIF Orientation tag rather than
//! re-encoding pixel data, preserving all metadata segments (EXIF, IPTC, XMP)
//! identically. Supports 90° CW, 90° CCW, and 180° rotations.
//!
//! The operation is cancellable: already-completed files are kept intact.
//! Progress is reported via a callback for UI notification display.
//!
//! This module uses zero external dependencies — it parses JPEG APP1/EXIF
//! segments and TIFF IFD entries directly from raw bytes.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Rotation direction for lossless JPEG transform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rotation {
    /// 90 degrees clockwise.
    Cw90,
    /// 90 degrees counter-clockwise.
    Ccw90,
    /// 180 degrees.
    Rotate180,
}

/// Progress callback for batch rotate operations.
/// Called after each file completes with (completed_count, total_count, current_path).
pub type ProgressFn = dyn Fn(usize, usize, &Path) + Send + Sync;

/// Result of a single file rotation attempt.
#[derive(Debug)]
pub enum RotateResult {
    /// File was rotated successfully.
    Ok,
    /// File was skipped (not a JPEG, or already at target orientation).
    Skipped(String),
    /// File failed to rotate.
    Error(String),
}

#[derive(Clone, Copy)]
enum ByteOrder {
    Little,
    Big,
}

fn read_u16(buf: &[u8], order: ByteOrder) -> u16 {
    match order {
        ByteOrder::Little => u16::from_le_bytes([buf[0], buf[1]]),
        ByteOrder::Big => u16::from_be_bytes([buf[0], buf[1]]),
    }
}

fn read_u32(buf: &[u8], order: ByteOrder) -> u32 {
    match order {
        ByteOrder::Little => u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]),
        ByteOrder::Big => u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]),
    }
}

fn write_u16_in_place(data: &mut [u8], offset: usize, value: u16, order: ByteOrder) {
    let bytes = match order {
        ByteOrder::Little => value.to_le_bytes(),
        ByteOrder::Big => value.to_be_bytes(),
    };
    data[offset] = bytes[0];
    data[offset + 1] = bytes[1];
}

/// Find the byte range of the APP1 EXIF segment within JPEG data.
/// Returns (segment_start_after_marker_and_length, tiff_data_offset, segment_payload_len).
/// `segment_start_after_marker_and_length` is the offset right after FF E1 <len:2>.
fn find_exif_app1(data: &[u8]) -> Option<(usize, usize)> {
    let exif_header = b"Exif\x00\x00";
    let mut pos = 2; // skip SOI (FF D8)
    while pos + 4 < data.len() {
        if data[pos] != 0xFF {
            return None;
        }
        let marker = data[pos + 1];
        if marker == 0xE1 {
            // APP1 — check for Exif header after the 2-byte length field
            let payload_start = pos + 4; // after FF E1 <len:2>
            if payload_start + exif_header.len() <= data.len()
                && &data[payload_start..payload_start + exif_header.len()] == exif_header
            {
                let tiff_start = payload_start + exif_header.len();
                return Some((pos, tiff_start));
            }
        }
        // Skip to next segment
        if marker == 0xDA || marker == 0xD9 {
            return None;
        }
        if pos + 3 >= data.len() {
            return None;
        }
        let seg_len = u16::from_be_bytes([data[pos + 2], data[pos + 3]]) as usize;
        pos += 2 + seg_len;
    }
    None
}

/// Read the current EXIF Orientation tag from JPEG data.
/// Returns None if no EXIF APP1 segment or no Orientation tag found.
fn read_orientation_from_data(data: &[u8]) -> Option<u16> {
    let (_app1_pos, tiff_start) = find_exif_app1(data)?;
    if tiff_start + 8 > data.len() {
        return None;
    }

    let byte_order = match &data[tiff_start..tiff_start + 2] {
        b"II" => ByteOrder::Little,
        b"MM" => ByteOrder::Big,
        _ => return None,
    };

    let ifd_offset = read_u32(&data[tiff_start + 4..tiff_start + 8], byte_order) as usize;
    let ifd_abs = tiff_start + ifd_offset;
    if ifd_abs + 2 > data.len() {
        return None;
    }

    let entry_count = read_u16(&data[ifd_abs..ifd_abs + 2], byte_order) as usize;
    let entries_start = ifd_abs + 2;

    for i in 0..entry_count {
        let entry_off = entries_start + i * 12;
        if entry_off + 12 > data.len() {
            break;
        }
        let tag = read_u16(&data[entry_off..entry_off + 2], byte_order);
        if tag == 0x0112 {
            // Orientation tag: type SHORT (3), count 1, value in bytes 8–9
            let value_off = entry_off + 8;
            return Some(read_u16(&data[value_off..value_off + 2], byte_order));
        }
    }
    None
}

/// Write the EXIF Orientation tag value in-place within JPEG data.
/// Returns Err if the tag cannot be located.
fn write_orientation_in_data(data: &mut [u8], orientation: u16) -> Result<(), String> {
    let (_app1_pos, tiff_start) = find_exif_app1(data)
        .ok_or_else(|| "no EXIF APP1 segment found".to_string())?;
    if tiff_start + 8 > data.len() {
        return Err("EXIF segment too short for TIFF header".into());
    }

    let byte_order = match &data[tiff_start..tiff_start + 2] {
        b"II" => ByteOrder::Little,
        b"MM" => ByteOrder::Big,
        _ => return Err("invalid TIFF byte order".into()),
    };

    let ifd_offset = read_u32(&data[tiff_start + 4..tiff_start + 8], byte_order) as usize;
    let ifd_abs = tiff_start + ifd_offset;
    if ifd_abs + 2 > data.len() {
        return Err("IFD offset out of bounds".into());
    }

    let entry_count = read_u16(&data[ifd_abs..ifd_abs + 2], byte_order) as usize;
    let entries_start = ifd_abs + 2;

    for i in 0..entry_count {
        let entry_off = entries_start + i * 12;
        if entry_off + 12 > data.len() {
            break;
        }
        let tag = read_u16(&data[entry_off..entry_off + 2], byte_order);
        if tag == 0x0112 {
            let value_off = entry_off + 8;
            write_u16_in_place(data, value_off, orientation, byte_order);
            return Ok(());
        }
    }
    Err("Orientation tag not found in IFD0".into())
}

/// Compose two EXIF Orientation values: apply `new_op` after `existing`.
/// Only handles the pure rotation subset (1, 3, 6, 8).
fn compose_orientation(existing: u16, new_op: Rotation) -> u16 {
    let existing_steps = match existing {
        1 => 0u8,
        6 => 1,
        3 => 2,
        8 => 3,
        _ => 0,
    };
    let op_steps = match new_op {
        Rotation::Cw90 => 1u8,
        Rotation::Rotate180 => 2,
        Rotation::Ccw90 => 3,
    };
    let combined = (existing_steps + op_steps) % 4;
    match combined {
        0 => 1,
        1 => 6,
        2 => 3,
        3 => 8,
        _ => 1,
    }
}

/// Rotate a single JPEG file losslessly by updating its EXIF Orientation tag.
pub fn rotate_single(path: &Path, rotation: Rotation) -> RotateResult {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if !matches!(ext.to_lowercase().as_str(), "jpg" | "jpeg") {
        return RotateResult::Skipped(format!("not a JPEG: {}", ext));
    }

    let mut data = match std::fs::read(path) {
        Ok(d) => d,
        Err(e) => return RotateResult::Error(format!("read: {}", e)),
    };

    let current = read_orientation_from_data(&data).unwrap_or(1);
    let target = compose_orientation(current, rotation);

    if target == current {
        return RotateResult::Skipped("already at target orientation".into());
    }

    if let Err(e) = write_orientation_in_data(&mut data, target) {
        return RotateResult::Error(e);
    }

    match std::fs::write(path, &data) {
        Ok(()) => RotateResult::Ok,
        Err(e) => RotateResult::Error(format!("write: {}", e)),
    }
}

/// Batch rotate multiple JPEG files losslessly with progress reporting.
/// Returns (completed, skipped, errors) counts.
/// The `cancelled` flag can be set externally to stop processing early;
/// already-completed files are kept intact.
pub fn batch_rotate(
    paths: &[&Path],
    rotation: Rotation,
    progress: &ProgressFn,
    cancelled: &AtomicBool,
) -> (usize, usize, usize) {
    let total = paths.len();
    let mut completed = 0usize;
    let mut skipped = 0usize;
    let mut errors = 0usize;

    for (i, path) in paths.iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        match rotate_single(path, rotation) {
            RotateResult::Ok => completed += 1,
            RotateResult::Skipped(_) => skipped += 1,
            RotateResult::Error(_) => errors += 1,
        }
        progress(i + 1, total, path);
    }

    (completed, skipped, errors)
}

#[cfg(test)]
mod bl3454_tests {
    use super::*;

    /// Build a minimal valid JPEG with an EXIF APP1 segment containing an Orientation tag.
    fn jpeg_with_exif_orientation(dir: &Path, orientation: u16) -> std::path::PathBuf {
        let mut data: Vec<u8> = vec![0xFF, 0xD8]; // SOI

        // Build TIFF/EXIF content (little-endian)
        let mut tiff: Vec<u8> = Vec::new();
        tiff.extend_from_slice(b"II"); // little-endian
        tiff.extend_from_slice(&42u16.to_le_bytes()); // TIFF magic
        tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset
        tiff.extend_from_slice(&1u16.to_le_bytes()); // 1 IFD entry
        // Entry: tag=0x0112 (Orientation), type=3 (SHORT), count=1
        tiff.extend_from_slice(&0x0112u16.to_le_bytes());
        tiff.extend_from_slice(&3u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&orientation.to_le_bytes());
        tiff.extend_from_slice(&[0u8, 0u8]); // padding
        tiff.extend_from_slice(&0u32.to_le_bytes()); // next IFD = 0

        // APP1 segment
        let exif_payload_len = 6 + tiff.len();
        let app1_len = (exif_payload_len + 2) as u16;
        data.extend_from_slice(&[0xFF, 0xE1]);
        data.extend_from_slice(&app1_len.to_be_bytes());
        data.extend_from_slice(b"Exif\x00\x00");
        data.extend_from_slice(&tiff);

        // Minimal valid JPEG image data
        data.extend_from_slice(&[0xFF, 0xDB, 0x00, 0x43, 0x00]);
        data.extend_from_slice(&[16u8; 64]);
        data.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00]);
        data.extend_from_slice(&[0xFF, 0xC4, 0x00, 0x1F, 0x00]);
        data.extend_from_slice(&[0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
        data.extend_from_slice(&[0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B]);
        data.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]);
        data.push(0x7F);
        data.extend_from_slice(&[0xFF, 0xD9]); // EOI

        // Use a unique counter to avoid filename collisions in batch tests
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = dir.join(format!("test_orient_{}_{}.jpg", orientation, id));
        std::fs::write(&path, &data).unwrap();
        path
    }

    #[test]
    fn bl3454_compose_orientation_cw90_from_normal() {
        assert_eq!(compose_orientation(1, Rotation::Cw90), 6, "BL3454: normal + CW90 = 6");
    }

    #[test]
    fn bl3454_compose_orientation_ccw90_from_normal() {
        assert_eq!(compose_orientation(1, Rotation::Ccw90), 8, "BL3454: normal + CCW90 = 8");
    }

    #[test]
    fn bl3454_compose_orientation_180_from_normal() {
        assert_eq!(compose_orientation(1, Rotation::Rotate180), 3, "BL3454: normal + 180 = 3");
    }

    #[test]
    fn bl3454_compose_orientation_wraps_at_360() {
        let mut o = 1u16;
        for _ in 0..4 {
            o = compose_orientation(o, Rotation::Cw90);
        }
        assert_eq!(o, 1, "BL3454: four CW90 rotations must return to normal");
    }

    #[test]
    fn bl3454_rotate_single_updates_exif_orientation() {
        let dir = tempfile::tempdir().unwrap();
        let path = jpeg_with_exif_orientation(dir.path(), 1);

        let result = rotate_single(&path, Rotation::Cw90);
        assert!(matches!(result, RotateResult::Ok), "BL3454: rotate_single must succeed");

        let data = std::fs::read(&path).unwrap();
        let new_orient = read_orientation_from_data(&data).expect("BL3454: must read orientation after rotate");
        assert_eq!(new_orient, 6, "BL3454: orientation must be 6 after CW90 from normal");
    }

    #[test]
    fn bl3454_rotate_single_skips_non_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.png");
        std::fs::write(&path, b"not a jpeg").unwrap();

        let result = rotate_single(&path, Rotation::Cw90);
        assert!(matches!(result, RotateResult::Skipped(_)), "BL3454: non-JPEG must be skipped");
    }

    #[test]
    fn bl3454_batch_rotate_reports_progress_and_respects_cancel() {
        let dir = tempfile::tempdir().unwrap();
        let paths: Vec<std::path::PathBuf> = (0..5)
            .map(|_| jpeg_with_exif_orientation(dir.path(), 1))
            .collect();
        let path_refs: Vec<&Path> = paths.iter().map(|p| p.as_path()).collect();

        let progress_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let pc = progress_count.clone();
        let cancelled = std::sync::Arc::new(AtomicBool::new(false));
        let cancel_clone = cancelled.clone();

        let progress: Box<ProgressFn> = Box::new(move |done, _total, _path| {
            pc.fetch_add(1, Ordering::Relaxed);
            if done >= 2 {
                cancel_clone.store(true, Ordering::Relaxed);
            }
        });

        let (completed, _skipped, _errors) = batch_rotate(&path_refs, Rotation::Cw90, &*progress, &cancelled);

        assert_eq!(completed, 2, "BL3454: batch must stop at 2 when cancelled");
        assert_eq!(
            progress_count.load(Ordering::Relaxed),
            2,
            "BL3454: progress callback must fire exactly for processed files"
        );

        // Verify completed files have updated orientation
        let d0 = std::fs::read(&paths[0]).unwrap();
        assert_eq!(read_orientation_from_data(&d0).unwrap(), 6, "BL3454: first file must be rotated");
        let d1 = std::fs::read(&paths[1]).unwrap();
        assert_eq!(read_orientation_from_data(&d1).unwrap(), 6, "BL3454: second file must be rotated");
        // Third file should still be at orientation 1
        let d2 = std::fs::read(&paths[2]).unwrap();
        assert_eq!(read_orientation_from_data(&d2).unwrap(), 1, "BL3454: third file must not be rotated after cancel");
    }

    #[test]
    fn bl3454_metadata_preserved_after_rotate() {
        let dir = tempfile::tempdir().unwrap();
        let path = jpeg_with_exif_orientation(dir.path(), 1);
        let original_data = std::fs::read(&path).unwrap();

        rotate_single(&path, Rotation::Cw90);
        let rotated_data = std::fs::read(&path).unwrap();

        assert_eq!(
            original_data.len(),
            rotated_data.len(),
            "BL3454: file size must be unchanged after lossless rotate"
        );

        let diffs: usize = original_data
            .iter()
            .zip(rotated_data.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert!(diffs >= 1 && diffs <= 2, "BL3454: 1-2 bytes must differ (orientation value), got {}", diffs);
    }
}
