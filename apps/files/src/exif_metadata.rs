//! BL2669: EXIF metadata extraction for the image viewer metadata panel.
//! Extracts date, dimensions, camera model, and GPS coordinates from JPEG/TIFF
//! files using kamadak-exif (lib name: `exif`). Missing fields are omitted.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::Path;

/// Parsed EXIF metadata for display in the metadata panel.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageMetadata {
    pub date: Option<String>,
    pub dimensions: Option<String>,
    pub file_size: Option<String>,
    pub camera_model: Option<String>,
    pub gps_coordinates: Option<String>,
}

impl ImageMetadata {
    pub fn has_any(&self) -> bool {
        self.date.is_some()
            || self.dimensions.is_some()
            || self.file_size.is_some()
            || self.camera_model.is_some()
            || self.gps_coordinates.is_some()
    }

    /// Returns (label, value) pairs for non-None fields, in display order.
    pub fn rows(&self) -> Vec<(String, String)> {
        let mut rows = Vec::new();
        if let Some(ref d) = self.date {
            rows.push(("Date".into(), d.clone()));
        }
        if let Some(ref dim) = self.dimensions {
            rows.push(("Dimensions".into(), dim.clone()));
        }
        if let Some(ref sz) = self.file_size {
            rows.push(("File size".into(), sz.clone()));
        }
        if let Some(ref cam) = self.camera_model {
            rows.push(("Camera".into(), cam.clone()));
        }
        if let Some(ref gps) = self.gps_coordinates {
            rows.push(("GPS".into(), gps.clone()));
        }
        rows
    }
}

/// Extract EXIF metadata from an image file.
pub fn extract(path: &Path) -> Option<ImageMetadata> {
    let file = std::fs::File::open(path).ok()?;
    let mut bufreader = std::io::BufReader::new(file);
    let exif = exif::Reader::new().read_from_container(&mut bufreader).ok()?;

    let date = get_date(&exif);
    let dimensions = get_dimensions(&exif);
    let file_size = std::fs::metadata(path)
        .ok()
        .map(|m| format_size(m.len()));
    let camera_model = get_camera_model(&exif);
    let gps_coordinates = get_gps(&exif);

    let meta = ImageMetadata {
        date,
        dimensions,
        file_size,
        camera_model,
        gps_coordinates,
    };
    if meta.has_any() { Some(meta) } else { None }
}

fn get_tag(exif: &exif::Exif, tag: exif::Tag) -> Option<String> {
    exif.get_field(tag, exif::In::PRIMARY)
        .map(|f| f.display_value().to_string())
}

fn get_date(exif: &exif::Exif) -> Option<String> {
    get_tag(exif, exif::Tag::DateTimeOriginal)
        .or_else(|| get_tag(exif, exif::Tag::DateTimeDigitized))
        .or_else(|| get_tag(exif, exif::Tag::DateTime))
        .map(|s| format_exif_date(&s))
}

/// Convert EXIF date "YYYY:MM:DD HH:MM:SS" to "YYYY-MM-DD HH:MM:SS".
fn format_exif_date(s: &str) -> String {
    let trimmed = s.trim().trim_matches('"');
    if trimmed.len() >= 10 && trimmed.as_bytes()[4] == b':' && trimmed.as_bytes()[7] == b':' {
        let mut result = trimmed.to_string();
        unsafe {
            let bytes = result.as_bytes_mut();
            bytes[4] = b'-';
            bytes[7] = b'-';
        }
        result
    } else {
        trimmed.to_string()
    }
}

fn get_dimensions(exif: &exif::Exif) -> Option<String> {
    let w = get_tag(exif, exif::Tag::PixelXDimension)?;
    let h = get_tag(exif, exif::Tag::PixelYDimension)?;
    let w_num: u32 = w.trim().parse().ok()?;
    let h_num: u32 = h.trim().parse().ok()?;
    Some(format!("{} x {} px", w_num, h_num))
}

fn get_camera_model(exif: &exif::Exif) -> Option<String> {
    let make = get_tag(exif, exif::Tag::Make);
    let model = get_tag(exif, exif::Tag::Model);
    match (make, model) {
        (Some(mk), Some(md)) => {
            let mk = mk.trim().trim_matches('"');
            let md = md.trim().trim_matches('"');
            if mk.is_empty() && md.is_empty() { None }
            else if mk.is_empty() { Some(md.to_string()) }
            else if md.is_empty() { Some(mk.to_string()) }
            else { Some(format!("{} {}", mk, md)) }
        }
        (Some(mk), None) => {
            let mk = mk.trim().trim_matches('"');
            if mk.is_empty() { None } else { Some(mk.to_string()) }
        }
        (None, Some(md)) => {
            let md = md.trim().trim_matches('"');
            if md.is_empty() { None } else { Some(md.to_string()) }
        }
        (None, None) => None,
    }
}

fn get_gps(exif: &exif::Exif) -> Option<String> {
    let lat_ref = exif.get_field(exif::Tag::GPSLatitudeRef, exif::In::PRIMARY)?;
    let lat_val = exif.get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY)?;
    let lon_ref = exif.get_field(exif::Tag::GPSLongitudeRef, exif::In::PRIMARY)?;
    let lon_val = exif.get_field(exif::Tag::GPSLongitude, exif::In::PRIMARY)?;

    let lat = parse_gps_coord(&lat_val.display_value().to_string(), &lat_ref.display_value().to_string())?;
    let lon = parse_gps_coord(&lon_val.display_value().to_string(), &lon_ref.display_value().to_string())?;

    Some(format!("{:.4}, {:.4}", lat, lon))
}

/// Parse GPS coordinate from EXIF rational format "[num/den, num/den, num/den]"
/// with reference direction ("N", "S", "E", "W").
pub(crate) fn parse_gps_coord(value: &str, ref_dir: &str) -> Option<f64> {
    let trimmed = value.trim().trim_start_matches('[').trim_end_matches(']');
    let parts: Vec<&str> = trimmed.split(',').map(|s| s.trim()).collect();
    if parts.len() != 3 { return None; }
    let parse_rational = |s: &str| -> Option<f64> {
        let frac: Vec<&str> = s.trim().split('/').collect();
        if frac.len() == 2 {
            let num: f64 = frac[0].trim().parse().ok()?;
            let den: f64 = frac[1].trim().parse().ok()?;
            if den == 0.0 { None } else { Some(num / den) }
        } else {
            s.trim().parse().ok()
        }
    };
    let deg = parse_rational(parts[0])?;
    let min = parse_rational(parts[1])?;
    let sec = parse_rational(parts[2])?;
    let mut coord = deg + min / 60.0 + sec / 3600.0;
    let ref_upper = ref_dir.trim().trim_matches('"').to_uppercase();
    if ref_upper == "S" || ref_upper == "W" { coord = -coord; }
    Some(coord)
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 { format!("{} B", bytes) }
    else if bytes < 1024 * 1024 { format!("{:.1} KB", bytes as f64 / 1024.0) }
    else if bytes < 1024 * 1024 * 1024 { format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0)) }
    else { format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0)) }
}

// ---------------------------------------------------------------------------
// BL2669 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2669_tests {
    use super::*;
    use std::io::Write;

    fn jpeg_with_full_exif() -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(&[0xFF, 0xD8]); // SOI
        buf.extend_from_slice(&[0xFF, 0xE1]); // APP1
        let exif_payload = build_exif_payload();
        let app1_len = (exif_payload.len() + 2) as u16;
        buf.extend_from_slice(&app1_len.to_be_bytes());
        buf.extend_from_slice(&exif_payload);
        // Minimal image data
        buf.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00]);
        buf.extend_from_slice(&[
            0xFF, 0xC4, 0x00, 0x1F, 0x00, 0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x01,
            0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02,
            0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B,
        ]);
        buf.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0x7B, 0x40]);
        buf.extend_from_slice(&[0xFF, 0xD9]); // EOI
        buf
    }

    fn build_exif_payload() -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(b"Exif\x00\x00");
        let tiff_start = p.len();
        p.extend_from_slice(&[0x49, 0x49]); // II little-endian
        p.extend_from_slice(&42u16.to_le_bytes());
        p.extend_from_slice(&8u32.to_le_bytes()); // offset to first IFD

        let ifd0_entries: Vec<(u16, u16, u32, Vec<u8>)> = vec![
            (0x010F, 2, 8, b"TestCam\x00".to_vec()),
            (0x0110, 2, 7, b"XR-100\x00".to_vec()),
            (0x8769, 4, 1, vec![]), // ExifIFD placeholder
            (0x8825, 4, 1, vec![]), // GPSIFD placeholder
        ];
        let ifd0_count = ifd0_entries.len() as u16;
        let ifd0_offset = 8usize;
        let ifd0_header_size = 2 + ifd0_entries.len() * 12 + 4;
        let mut data_offset = ifd0_offset + ifd0_header_size;

        p.extend_from_slice(&ifd0_count.to_le_bytes());
        let mut data_blobs: Vec<Vec<u8>> = Vec::new();

        for (tag, typ, count, data) in &ifd0_entries {
            let inline = data.len() <= 4;
            let value_or_offset: u32 = if *tag == 0x8769 || *tag == 0x8825 {
                0
            } else if inline {
                let mut v = [0u8; 4];
                v[..data.len()].copy_from_slice(data);
                u32::from_le_bytes(v)
            } else {
                let off = data_offset as u32;
                data_blobs.push(data.clone());
                data_offset += data.len();
                off
            };
            p.extend_from_slice(&tag.to_le_bytes());
            p.extend_from_slice(&typ.to_le_bytes());
            p.extend_from_slice(&count.to_le_bytes());
            p.extend_from_slice(&value_or_offset.to_le_bytes());
        }
        p.extend_from_slice(&0u32.to_le_bytes());
        for blob in &data_blobs { p.extend_from_slice(blob); }

        // ExifIFD
        let exif_ifd_offset = (p.len() - tiff_start) as u32;
        let exif_entries: Vec<(u16, u16, u32, Vec<u8>)> = vec![
            (0x9003, 2, 20, b"2024:03:15 14:30:00\x00".to_vec()),
            (0xA002, 4, 1, 4032u32.to_le_bytes().to_vec()),
            (0xA003, 4, 1, 3024u32.to_le_bytes().to_vec()),
        ];
        let exif_count = exif_entries.len() as u16;
        let exif_header_size = 2 + exif_entries.len() * 12 + 4;
        let mut exif_data_offset = (p.len() - tiff_start) + exif_header_size;

        p.extend_from_slice(&exif_count.to_le_bytes());
        let mut exif_data_blobs: Vec<Vec<u8>> = Vec::new();
        for (tag, typ, count, data) in &exif_entries {
            let inline = data.len() <= 4;
            let value_or_offset: u32 = if inline {
                let mut v = [0u8; 4];
                v[..data.len()].copy_from_slice(data);
                u32::from_le_bytes(v)
            } else {
                let off = exif_data_offset as u32;
                exif_data_blobs.push(data.clone());
                exif_data_offset += data.len();
                off
            };
            p.extend_from_slice(&tag.to_le_bytes());
            p.extend_from_slice(&typ.to_le_bytes());
            p.extend_from_slice(&count.to_le_bytes());
            p.extend_from_slice(&value_or_offset.to_le_bytes());
        }
        p.extend_from_slice(&0u32.to_le_bytes());
        for blob in &exif_data_blobs { p.extend_from_slice(blob); }

        // GPSIFD
        let gps_ifd_offset = (p.len() - tiff_start) as u32;
        let lat_rational: Vec<u8> = {
            let mut v = Vec::new();
            v.extend_from_slice(&51u32.to_le_bytes()); v.extend_from_slice(&1u32.to_le_bytes());
            v.extend_from_slice(&30u32.to_le_bytes()); v.extend_from_slice(&1u32.to_le_bytes());
            v.extend_from_slice(&2664u32.to_le_bytes()); v.extend_from_slice(&100u32.to_le_bytes());
            v
        };
        let lon_rational: Vec<u8> = {
            let mut v = Vec::new();
            v.extend_from_slice(&0u32.to_le_bytes()); v.extend_from_slice(&1u32.to_le_bytes());
            v.extend_from_slice(&7u32.to_le_bytes()); v.extend_from_slice(&1u32.to_le_bytes());
            v.extend_from_slice(&4008u32.to_le_bytes()); v.extend_from_slice(&100u32.to_le_bytes());
            v
        };
        let gps_entries: Vec<(u16, u16, u32, Vec<u8>)> = vec![
            (0x0001, 2, 2, b"N\x00".to_vec()),
            (0x0002, 5, 3, lat_rational),
            (0x0003, 2, 2, b"W\x00".to_vec()),
            (0x0004, 5, 3, lon_rational),
        ];
        let gps_count = gps_entries.len() as u16;
        let gps_header_size = 2 + gps_entries.len() * 12 + 4;
        let mut gps_data_offset = (p.len() - tiff_start) + gps_header_size;

        p.extend_from_slice(&gps_count.to_le_bytes());
        let mut gps_data_blobs: Vec<Vec<u8>> = Vec::new();
        for (tag, typ, count, data) in &gps_entries {
            let inline = data.len() <= 4;
            let value_or_offset: u32 = if inline {
                let mut v = [0u8; 4];
                v[..data.len()].copy_from_slice(data);
                u32::from_le_bytes(v)
            } else {
                let off = gps_data_offset as u32;
                gps_data_blobs.push(data.clone());
                gps_data_offset += data.len();
                off
            };
            p.extend_from_slice(&tag.to_le_bytes());
            p.extend_from_slice(&typ.to_le_bytes());
            p.extend_from_slice(&count.to_le_bytes());
            p.extend_from_slice(&value_or_offset.to_le_bytes());
        }
        p.extend_from_slice(&0u32.to_le_bytes());
        for blob in &gps_data_blobs { p.extend_from_slice(blob); }

        // Patch IFD0 pointers
        let ifd0_base = tiff_start + 8 + 2;
        let exif_ptr_offset = ifd0_base + 2 * 12 + 8;
        let gps_ptr_offset = ifd0_base + 3 * 12 + 8;
        p[exif_ptr_offset..exif_ptr_offset + 4].copy_from_slice(&exif_ifd_offset.to_le_bytes());
        p[gps_ptr_offset..gps_ptr_offset + 4].copy_from_slice(&gps_ifd_offset.to_le_bytes());

        p
    }

    fn jpeg_without_exif() -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(&[0xFF, 0xD8]);
        buf.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00]);
        buf.extend_from_slice(&[
            0xFF, 0xC4, 0x00, 0x1F, 0x00, 0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x01,
            0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02,
            0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B,
        ]);
        buf.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0x7B, 0x40]);
        buf.extend_from_slice(&[0xFF, 0xD9]);
        buf
    }

    #[test]
    fn bl2669_full_exif_image_has_date_dimensions_camera_and_size() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("full_exif.jpg");
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(&jpeg_with_full_exif()).unwrap();
        drop(f);

        let meta = extract(&path).expect("BL2669: full EXIF image must produce metadata");

        assert!(meta.date.is_some(), "BL2669: date must be present");
        assert_eq!(meta.date.unwrap(), "2024-03-15 14:30:00");

        assert!(meta.dimensions.is_some(), "BL2669: dimensions must be present");
        assert_eq!(meta.dimensions.unwrap(), "4032 x 3024 px");

        assert!(meta.file_size.is_some(), "BL2669: file size must be present");

        assert!(meta.camera_model.is_some(), "BL2669: camera model must be present");
        let cam = meta.camera_model.unwrap();
        assert!(cam.contains("TestCam"), "got '{}'", cam);
        assert!(cam.contains("XR-100"), "got '{}'", cam);
    }

    #[test]
    fn bl2669_no_exif_image_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("no_exif.jpg");
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(&jpeg_without_exif()).unwrap();
        drop(f);

        assert!(extract(&path).is_none(), "BL2669: no-EXIF image must return None");
    }

    #[test]
    fn bl2669_rows_omits_missing_fields() {
        let meta = ImageMetadata {
            date: Some("2024-01-01 00:00:00".into()),
            dimensions: None,
            file_size: Some("1.2 MB".into()),
            camera_model: None,
            gps_coordinates: None,
        };
        let rows = meta.rows();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0, "Date");
        assert_eq!(rows[1].0, "File size");
    }

    #[test]
    fn bl2669_format_exif_date_replaces_colons() {
        assert_eq!(format_exif_date("2024:03:15 14:30:00"), "2024-03-15 14:30:00");
        assert_eq!(format_exif_date("\"2024:01:01 00:00:00\""), "2024-01-01 00:00:00");
    }

    #[test]
    fn bl2669_gps_parsing_produces_correct_decimal_degrees() {
        let lat = parse_gps_coord("[51/1, 30/1, 2664/100]", "\"N\"")
            .expect("valid GPS latitude must parse");
        assert!((lat - 51.5074).abs() < 0.001, "got {}", lat);

        let lon = parse_gps_coord("[0/1, 7/1, 4008/100]", "\"W\"")
            .expect("valid GPS longitude must parse");
        assert!((lon - (-0.1278)).abs() < 0.001, "got {}", lon);

        let lat_s = parse_gps_coord("[33/1, 51/1, 5400/100]", "\"S\"")
            .expect("southern latitude must parse");
        assert!(lat_s < 0.0, "S reference must produce negative, got {}", lat_s);
    }
}