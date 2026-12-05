//! JPEG with an EXIF timestamp. The picture is encoded at quality 92 (`JPEG_QUALITY`) and an APP1 segment with DateTime and DateTimeOriginal
//! (`YYYY:MM:DD HH:MM:SS`) is put right after the start-of-image marker, so Files, the Image Viewer and any EXIF reader date the capture.

/// The APP1 EXIF segment (marker, length, `Exif\0\0`, a little-endian TIFF with IFD0 {DateTime, ExifIFD} and the Exif IFD {DateTimeOriginal}).
pub fn exif_segment(datetime: &str) -> Vec<u8> {
    let mut dt = datetime.as_bytes().to_vec();
    dt.truncate(19);
    dt.resize(19, b'0');
    dt.push(0); // 20 bytes with the NUL
    let mut t: Vec<u8> = Vec::new();
    t.extend_from_slice(b"II\x2a\x00\x08\x00\x00\x00"); // header, IFD0 at 8
    // IFD0: 2 entries, at 8: count(2) + 2*12 + next(4) = 30 bytes -> ends at 38
    t.extend_from_slice(&2u16.to_le_bytes());
    let entry = |tag: u16, ty: u16, count: u32, val: u32| {
        let mut e = Vec::new();
        e.extend_from_slice(&tag.to_le_bytes());
        e.extend_from_slice(&ty.to_le_bytes());
        e.extend_from_slice(&count.to_le_bytes());
        e.extend_from_slice(&val.to_le_bytes());
        e
    };
    // DateTime (0x0132, ASCII, 20) -> its data at offset 38; ExifIFD pointer (0x8769, LONG) -> the Exif IFD at 58
    t.extend(entry(0x0132, 2, 20, 38));
    t.extend(entry(0x8769, 4, 1, 58));
    t.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(t.len(), 38);
    t.extend_from_slice(&dt); // 38..58
    // the Exif IFD at 58: 1 entry, DateTimeOriginal (0x9003) -> data at 58 + 2 + 12 + 4 = 76
    t.extend_from_slice(&1u16.to_le_bytes());
    t.extend(entry(0x9003, 2, 20, 76));
    t.extend_from_slice(&0u32.to_le_bytes());
    t.extend_from_slice(&dt);
    let mut seg = vec![0xFF, 0xE1];
    let len = (2 + 6 + t.len()) as u16;
    seg.extend_from_slice(&len.to_be_bytes());
    seg.extend_from_slice(b"Exif\0\0");
    seg.extend_from_slice(&t);
    seg
}

/// Encode RGB pixels as a JPEG of `quality` with the EXIF timestamp.
pub fn encode_jpeg(rgb: &[u8], w: u32, h: u32, quality: u8, datetime: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode(rgb, w, h, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())?;
    if out.len() < 2 || out[0] != 0xFF || out[1] != 0xD8 {
        return Err("the encoder did not produce a JPEG".into());
    }
    let mut with = out[..2].to_vec();
    with.extend(exif_segment(datetime));
    with.extend_from_slice(&out[2..]);
    Ok(with)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timestamp_is_read_back_by_an_exif_reader() {
        let rgb: Vec<u8> = (0..16 * 8 * 3).map(|i| (i % 251) as u8).collect();
        let jpeg = encode_jpeg(&rgb, 16, 8, 92, "2026:11:30 09:41:07").unwrap();
        let exif = exif::Reader::new().read_from_container(&mut std::io::Cursor::new(&jpeg)).expect("an EXIF block");
        let get = |tag| exif.get_field(tag, exif::In::PRIMARY).map(|f| f.display_value().to_string());
        assert_eq!(get(exif::Tag::DateTimeOriginal).as_deref(), Some("2026-11-30 09:41:07"));
        assert_eq!(get(exif::Tag::DateTime).as_deref(), Some("2026-11-30 09:41:07"));
        // and it is still a picture of the same size
        let img = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((img.width(), img.height()), (16, 8));
    }
}
