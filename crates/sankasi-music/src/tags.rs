//! Tag reading for the formats of BL2873: FLAC, MP3, AAC (m4a), OGG and WAV. MP3 reads ID3v2.3/2.4 frames, FLAC and OGG the Vorbis
//! comments, m4a the iTunes atoms; WAV and anything unreadable take their tags from the path (`Artist/Album/NN Title.ext`), as a
//! player without taglib has to. A file with no tags still gets a track.
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Flac,
    Mp3,
    Aac,
    Ogg,
    Wav,
}

impl Format {
    pub fn of(path: &Path) -> Option<Format> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "flac" => Some(Format::Flac),
            "mp3" => Some(Format::Mp3),
            "aac" | "m4a" => Some(Format::Aac),
            "ogg" | "oga" | "opus" => Some(Format::Ogg),
            "wav" => Some(Format::Wav),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub year: u32,
    pub track_no: u32,
    pub disc_no: u32,
    pub duration_ms: u64,
    pub disc_id: Option<String>,
}

/// Read the tags of `path`; the path supplies what the file does not.
pub fn read(path: &Path) -> Tags {
    let mut tags = match (Format::of(path), std::fs::read(path)) {
        (Some(Format::Mp3), Ok(b)) => id3(&b),
        (Some(Format::Flac), Ok(b)) => flac(&b),
        (Some(Format::Ogg), Ok(b)) => ogg(&b),
        (Some(Format::Aac), Ok(b)) => m4a(&b),
        _ => Tags::default(),
    };
    from_path(path, &mut tags);
    if tags.album_artist.is_empty() {
        tags.album_artist = tags.artist.clone();
    }
    tags
}

/// `Artist/Album/03 - Title.ext`, or `Artist/Album/Title.ext`: the missing fields of `t`.
fn from_path(path: &Path, t: &mut Tags) {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let (no, title) = split_track_prefix(stem);
    if t.title.is_empty() {
        t.title = title.to_string();
    }
    if t.track_no == 0 {
        t.track_no = no;
    }
    let mut parents = path.parent().into_iter().flat_map(|p| p.components().rev());
    let album = parents.next().and_then(|c| c.as_os_str().to_str()).unwrap_or("");
    let artist = parents.next().and_then(|c| c.as_os_str().to_str()).unwrap_or("");
    if t.album.is_empty() {
        t.album = album.to_string();
    }
    if t.artist.is_empty() {
        t.artist = artist.to_string();
    }
}

fn split_track_prefix(stem: &str) -> (u32, &str) {
    let digits = stem.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 3 {
        return (0, stem);
    }
    let no = stem[..digits].parse().unwrap_or(0);
    let rest = stem[digits..].trim_start_matches(|c: char| c == ' ' || c == '-' || c == '.' || c == '_');
    (no, if rest.is_empty() { stem } else { rest })
}

fn num(s: &str) -> u32 {
    s.split(|c: char| !c.is_ascii_digit()).find(|p| !p.is_empty()).and_then(|p| p.parse().ok()).unwrap_or(0)
}

fn synchsafe(b: &[u8]) -> usize {
    b.iter().take(4).fold(0usize, |a, x| (a << 7) | (*x as usize & 0x7f))
}

fn id3_text(frame: &[u8]) -> String {
    let Some((&enc, body)) = frame.split_first() else { return String::new() };
    let s = match enc {
        1 | 2 => {
            let (le, body) = match body {
                [0xff, 0xfe, r @ ..] => (true, r),
                [0xfe, 0xff, r @ ..] => (false, r),
                r => (enc == 1, r),
            };
            let units: Vec<u16> = body.chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(body).into_owned(),
    };
    s.trim_end_matches('\0').trim().to_string()
}

/// ID3v2.3 and 2.4 text frames (TIT2 TPE1 TALB TPE2 TYER TDRC TRCK TPOS TLEN) and TXXX `MusicBrainz Disc Id`.
pub fn id3(b: &[u8]) -> Tags {
    let mut t = Tags::default();
    if b.len() < 10 || &b[..3] != b"ID3" {
        return t;
    }
    let version = b[3];
    let size = synchsafe(&b[6..10]).min(b.len() - 10);
    let mut i = 10;
    let end = 10 + size;
    while i + 10 <= end {
        let id = &b[i..i + 4];
        if id[0] == 0 {
            break;
        }
        let len = if version >= 4 { synchsafe(&b[i + 4..i + 8]) } else { u32::from_be_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize };
        let body_end = (i + 10 + len).min(end);
        let body = &b[i + 10..body_end];
        let text = id3_text(body);
        match id {
            b"TIT2" => t.title = text,
            b"TPE1" => t.artist = text,
            b"TALB" => t.album = text,
            b"TPE2" => t.album_artist = text,
            b"TYER" | b"TDRC" => t.year = num(&text),
            b"TRCK" => t.track_no = num(&text),
            b"TPOS" => t.disc_no = num(&text),
            b"TLEN" => t.duration_ms = text.parse().unwrap_or(0),
            b"TXXX" => {
                // encoding, description, 0, value
                if let Some((&enc, rest)) = body.split_first() {
                    let parts: Vec<&[u8]> = rest.splitn(2, |c| *c == 0).collect();
                    if parts.len() == 2 {
                        let desc = String::from_utf8_lossy(parts[0]).to_ascii_lowercase();
                        if desc.contains("musicbrainz disc id") || desc == "discid" {
                            let mut with_enc = vec![enc];
                            with_enc.extend_from_slice(parts[1]);
                            let v = id3_text(&with_enc);
                            if !v.is_empty() {
                                t.disc_id = Some(v);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        i = body_end;
    }
    t
}

fn vorbis_comments(block: &[u8], t: &mut Tags) {
    let rd = |p: usize| block.get(p..p + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize);
    let Some(vlen) = rd(0) else { return };
    let mut p = 4 + vlen;
    let Some(n) = rd(p) else { return };
    p += 4;
    for _ in 0..n {
        let Some(len) = rd(p) else { return };
        p += 4;
        let Some(c) = block.get(p..p + len) else { return };
        p += len;
        let c = String::from_utf8_lossy(c);
        let Some((k, v)) = c.split_once('=') else { continue };
        let v = v.trim().to_string();
        match k.to_ascii_uppercase().as_str() {
            "TITLE" => t.title = v,
            "ARTIST" => t.artist = v,
            "ALBUM" => t.album = v,
            "ALBUMARTIST" => t.album_artist = v,
            "DATE" | "YEAR" => t.year = num(&v),
            "TRACKNUMBER" => t.track_no = num(&v),
            "DISCNUMBER" => t.disc_no = num(&v),
            "MUSICBRAINZ_DISCID" | "DISCID" => t.disc_id = Some(v),
            _ => {}
        }
    }
}

/// FLAC: the VORBIS_COMMENT metadata block (type 4), the STREAMINFO block for the duration.
pub fn flac(b: &[u8]) -> Tags {
    let mut t = Tags::default();
    if b.len() < 8 || &b[..4] != b"fLaC" {
        return t;
    }
    let mut i = 4;
    loop {
        let Some(h) = b.get(i..i + 4) else { break };
        let last = h[0] & 0x80 != 0;
        let kind = h[0] & 0x7f;
        let len = ((h[1] as usize) << 16) | ((h[2] as usize) << 8) | h[3] as usize;
        let Some(body) = b.get(i + 4..i + 4 + len) else { break };
        match kind {
            0 if len >= 18 => {
                let rate = ((body[10] as u64) << 12) | ((body[11] as u64) << 4) | (body[12] as u64 >> 4);
                let samples = ((body[13] as u64 & 0x0f) << 32) | u32::from_be_bytes([body[14], body[15], body[16], body[17]]) as u64;
                if rate > 0 {
                    t.duration_ms = samples * 1000 / rate;
                }
            }
            4 => vorbis_comments(body, &mut t),
            _ => {}
        }
        if last {
            break;
        }
        i += 4 + len;
    }
    t
}

/// OGG Vorbis and Opus: the comment header, found by its marker in the first pages.
pub fn ogg(b: &[u8]) -> Tags {
    let mut t = Tags::default();
    if b.len() < 4 || &b[..4] != b"OggS" {
        return t;
    }
    let head = &b[..b.len().min(1 << 16)];
    for marker in [&b"\x03vorbis"[..], &b"OpusTags"[..]] {
        if let Some(at) = head.windows(marker.len()).position(|w| w == marker) {
            vorbis_comments(&head[at + marker.len()..], &mut t);
            break;
        }
    }
    t
}

/// m4a / AAC: the iTunes atoms under moov/udta/meta/ilst (`©nam` `©ART` `©alb` `aART` `©day` `trkn`).
pub fn m4a(b: &[u8]) -> Tags {
    let mut t = Tags::default();
    fn walk(b: &[u8], t: &mut Tags) {
        let mut i = 0;
        while i + 8 <= b.len() {
            let size = u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
            let kind = &b[i + 4..i + 8];
            if size < 8 || i + size > b.len() {
                break;
            }
            let body = &b[i + 8..i + size];
            match kind {
                b"moov" | b"udta" | b"ilst" => walk(body, t),
                b"meta" => walk(body.get(4..).unwrap_or(&[]), t),
                b"\xa9nam" | b"\xa9ART" | b"\xa9alb" | b"aART" | b"\xa9day" | b"trkn" => {
                    // data atom: size, "data", flags(4), reserved(4), value
                    if body.len() > 16 && &body[4..8] == b"data" {
                        let v = &body[16..];
                        match kind {
                            b"trkn" => t.track_no = v.get(3).copied().unwrap_or(0) as u32,
                            _ => {
                                let s = String::from_utf8_lossy(v).trim().to_string();
                                match kind {
                                    b"\xa9nam" => t.title = s,
                                    b"\xa9ART" => t.artist = s,
                                    b"\xa9alb" => t.album = s,
                                    b"aART" => t.album_artist = s,
                                    _ => t.year = num(&s),
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
            i += size;
        }
    }
    walk(b, &mut t);
    t
}

/// Test and tool helpers: tagged files in the formats above.
pub mod build {
    pub fn id3v24(title: &str, artist: &str, album: &str, year: u32, track: u32, disc_id: Option<&str>) -> Vec<u8> {
        fn frame(id: &str, text: &str) -> Vec<u8> {
            let mut body = vec![3u8];
            body.extend_from_slice(text.as_bytes());
            let mut f = id.as_bytes().to_vec();
            let n = body.len();
            f.extend_from_slice(&[((n >> 21) & 0x7f) as u8, ((n >> 14) & 0x7f) as u8, ((n >> 7) & 0x7f) as u8, (n & 0x7f) as u8, 0, 0]);
            f.extend(body);
            f
        }
        let mut frames = Vec::new();
        frames.extend(frame("TIT2", title));
        frames.extend(frame("TPE1", artist));
        frames.extend(frame("TALB", album));
        frames.extend(frame("TDRC", &year.to_string()));
        frames.extend(frame("TRCK", &track.to_string()));
        if let Some(d) = disc_id {
            let mut body = vec![3u8];
            body.extend_from_slice(b"MusicBrainz Disc Id\0");
            body.extend_from_slice(d.as_bytes());
            let n = body.len();
            frames.extend_from_slice(b"TXXX");
            frames.extend_from_slice(&[((n >> 21) & 0x7f) as u8, ((n >> 14) & 0x7f) as u8, ((n >> 7) & 0x7f) as u8, (n & 0x7f) as u8, 0, 0]);
            frames.extend(body);
        }
        let n = frames.len();
        let mut out = b"ID3\x04\x00\x00".to_vec();
        out.extend_from_slice(&[((n >> 21) & 0x7f) as u8, ((n >> 14) & 0x7f) as u8, ((n >> 7) & 0x7f) as u8, (n & 0x7f) as u8]);
        out.extend(frames);
        out.extend_from_slice(&[0xff, 0xfb, 0x90, 0x00]); // a frame header, so the file is not only tags
        out
    }

    fn vorbis_block(title: &str, artist: &str, album: &str, year: u32, track: u32, disc_id: Option<&str>) -> Vec<u8> {
        let vendor = b"sankasi";
        let mut comments = vec![format!("TITLE={title}"), format!("ARTIST={artist}"), format!("ALBUM={album}"), format!("DATE={year}"), format!("TRACKNUMBER={track}")];
        if let Some(d) = disc_id {
            comments.push(format!("MUSICBRAINZ_DISCID={d}"));
        }
        let mut b = (vendor.len() as u32).to_le_bytes().to_vec();
        b.extend_from_slice(vendor);
        b.extend_from_slice(&(comments.len() as u32).to_le_bytes());
        for c in comments {
            b.extend_from_slice(&(c.len() as u32).to_le_bytes());
            b.extend_from_slice(c.as_bytes());
        }
        b
    }

    pub fn flac(title: &str, artist: &str, album: &str, year: u32, track: u32, disc_id: Option<&str>, duration_s: u64) -> Vec<u8> {
        let mut out = b"fLaC".to_vec();
        // STREAMINFO: 44100 Hz, `duration_s` seconds
        let samples = duration_s * 44100;
        let mut si = vec![0u8; 34];
        si[10] = (44100u32 >> 12) as u8;
        si[11] = ((44100u32 >> 4) & 0xff) as u8;
        si[12] = (((44100u32 & 0x0f) << 4) as u8) | (((samples >> 32) & 0x0f) as u8);
        si[13] = ((samples >> 24) & 0xff) as u8;
        si[14] = ((samples >> 16) & 0xff) as u8;
        si[15] = ((samples >> 8) & 0xff) as u8;
        si[16] = (samples & 0xff) as u8;
        // layout above: bytes 10..13 rate/channels, 13 low 4 bits are samples bits 32..35 per the spec reader in `flac`
        si[13] = ((samples >> 32) & 0x0f) as u8;
        si[14..18].copy_from_slice(&((samples & 0xffff_ffff) as u32).to_be_bytes());
        out.extend_from_slice(&[0x00, 0, 0, 34]);
        out.extend(si);
        let vc = vorbis_block(title, artist, album, year, track, disc_id);
        let n = vc.len();
        out.extend_from_slice(&[0x84, (n >> 16) as u8, (n >> 8) as u8, n as u8]);
        out.extend(vc);
        out
    }

    pub fn ogg(title: &str, artist: &str, album: &str, year: u32, track: u32) -> Vec<u8> {
        let mut out = b"OggS".to_vec();
        out.extend_from_slice(&[0u8; 24]);
        out.extend_from_slice(b"\x03vorbis");
        out.extend(vorbis_block(title, artist, album, year, track, None));
        out
    }

    pub fn m4a(title: &str, artist: &str, album: &str) -> Vec<u8> {
        fn atom(kind: &[u8], body: &[u8]) -> Vec<u8> {
            let mut a = ((body.len() + 8) as u32).to_be_bytes().to_vec();
            a.extend_from_slice(kind);
            a.extend_from_slice(body);
            a
        }
        fn text(kind: &[u8], v: &str) -> Vec<u8> {
            let mut data = vec![0, 0, 0, 1, 0, 0, 0, 0];
            data.extend_from_slice(v.as_bytes());
            atom(kind, &atom(b"data", &data))
        }
        let mut ilst = text(b"\xa9nam", title);
        ilst.extend(text(b"\xa9ART", artist));
        ilst.extend(text(b"\xa9alb", album));
        let mut meta = vec![0, 0, 0, 0];
        meta.extend(atom(b"ilst", &ilst));
        atom(b"moov", &atom(b"udta", &atom(b"meta", &meta)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_five_formats_are_recognised_by_extension() {
        for (n, f) in [("a.flac", Format::Flac), ("a.MP3", Format::Mp3), ("a.m4a", Format::Aac), ("a.aac", Format::Aac), ("a.ogg", Format::Ogg), ("a.wav", Format::Wav)] {
            assert_eq!(Format::of(Path::new(n)), Some(f), "{n}");
        }
        assert_eq!(Format::of(Path::new("cover.jpg")), None);
        assert_eq!(Format::of(Path::new("noext")), None);
    }

    #[test]
    fn id3_flac_ogg_and_m4a_tags_are_read() {
        let t = id3(&build::id3v24("Blue in Green", "Miles Davis", "Kind of Blue", 1959, 3, Some("abc123")));
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str(), t.year, t.track_no), ("Blue in Green", "Miles Davis", "Kind of Blue", 1959, 3));
        assert_eq!(t.disc_id.as_deref(), Some("abc123"));
        let t = flac(&build::flac("So What", "Miles Davis", "Kind of Blue", 1959, 1, Some("d1"), 545));
        assert_eq!((t.title.as_str(), t.track_no, t.year, t.duration_ms), ("So What", 1, 1959, 545_000));
        assert_eq!(t.disc_id.as_deref(), Some("d1"));
        let t = ogg(&build::ogg("Freddie", "Miles Davis", "Kind of Blue", 1959, 4));
        assert_eq!((t.title.as_str(), t.track_no), ("Freddie", 4));
        let t = m4a(&build::m4a("Flamenco", "Miles Davis", "Kind of Blue"));
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str()), ("Flamenco", "Miles Davis", "Kind of Blue"));
    }

    #[test]
    fn a_file_without_tags_takes_artist_album_and_track_from_its_path() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("Nina Simone/Pastel Blues/04 - Sinnerman.wav");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"RIFF").unwrap();
        let t = read(&p);
        assert_eq!((t.artist.as_str(), t.album.as_str(), t.title.as_str(), t.track_no), ("Nina Simone", "Pastel Blues", "Sinnerman", 4));
        assert_eq!(t.album_artist, "Nina Simone");
    }

    #[test]
    fn a_broken_or_truncated_tag_does_not_panic() {
        for bytes in [&b"ID3"[..], b"ID3\x04\x00\x00\x00\x00\x00\x10TIT2", b"fLaC\x00", b"OggS", b""] {
            let _ = id3(bytes);
            let _ = flac(bytes);
            let _ = ogg(bytes);
            let _ = m4a(bytes);
        }
    }
}
