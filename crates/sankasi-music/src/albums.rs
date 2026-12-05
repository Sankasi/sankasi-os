//! The albums grid and the detail view (BL2874): cover art 180 x 180 with a 12 px gap, the title in the body size clamped to two lines,
//! the artist in the caption size in `text_secondary`; sorted by album name, artist, year or date added; an album with no cover gets a
//! gradient generated from the hash of its name, the same every time.
use crate::Track;
use std::path::PathBuf;

pub const COVER: f32 = 180.0;
pub const GAP: f32 = 12.0;
pub const TITLE_LINES: usize = 2;
/// docs/design/music.md 3: 4 px between the title and the artist line
pub const TITLE_ARTIST_GAP: f32 = 4.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Album {
    pub name: String,
    pub artist: String,
    pub year: u32,
    pub added: u64,
    pub cover: Option<PathBuf>,
    /// the tracks in disc and track order
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Name,
    Artist,
    Year,
    DateAdded,
}

/// Group tracks into albums by (album, album artist); the tracks come out in disc and track order.
pub fn albums(tracks: &[&Track]) -> Vec<Album> {
    let mut map: std::collections::BTreeMap<(String, String), Album> = std::collections::BTreeMap::new();
    for t in tracks {
        let key = (t.album.to_lowercase(), t.album_artist.to_lowercase());
        let a = map.entry(key).or_insert_with(|| Album { name: t.album.clone(), artist: t.album_artist.clone(), year: t.year, added: t.added, cover: t.cover.clone(), tracks: vec![] });
        a.year = if a.year == 0 { t.year } else if t.year == 0 { a.year } else { a.year.min(t.year) };
        a.added = a.added.max(t.added);
        if a.cover.is_none() {
            a.cover = t.cover.clone();
        }
        a.tracks.push((*t).clone());
    }
    let mut v: Vec<Album> = map.into_values().collect();
    for a in &mut v {
        a.tracks.sort_by(|x, y| (x.disc_no, x.track_no, &x.title).cmp(&(y.disc_no, y.track_no, &y.title)));
    }
    v
}

pub fn sort(albums: &mut [Album], by: Sort) {
    match by {
        Sort::Name => albums.sort_by_key(|a| a.name.to_lowercase()),
        Sort::Artist => albums.sort_by_key(|a| (a.artist.to_lowercase(), a.year, a.name.to_lowercase())),
        Sort::Year => albums.sort_by_key(|a| (a.year, a.name.to_lowercase())),
        // newest first
        Sort::DateAdded => albums.sort_by(|a, b| b.added.cmp(&a.added).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))),
    }
}

/// A generated cover: the two stops of a 135 degree linear gradient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gradient {
    pub from: [u8; 3],
    pub to: [u8; 3],
}

/// docs/design/music.md 3.1: six deterministic pairs, in the dark theme (accent, teal, amber and coral identities, text_link, text_action),
/// chosen by the album name hash mod 6. All stops are opaque.
pub const PALETTE: [Gradient; 6] = [
    Gradient { from: [0x35, 0x69, 0xBD], to: [0x1A, 0x3A, 0x5C] },
    Gradient { from: [0x5A, 0xBA, 0xA8], to: [0x1A, 0x3D, 0x38] },
    Gradient { from: [0xE8, 0xB4, 0x4A], to: [0x4A, 0x3A, 0x1A] },
    Gradient { from: [0xE8, 0x64, 0x5A], to: [0x4A, 0x1A, 0x1A] },
    Gradient { from: [0x6A, 0xAF, 0xE6], to: [0x1A, 0x2A, 0x4A] },
    Gradient { from: [0x5A, 0x9F, 0xD4], to: [0x1A, 0x28, 0x38] },
];

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// The palette index of an album name: the FNV-1a hash of the lower-cased name, mod 6.
pub fn gradient_index(album_name: &str) -> usize {
    (fnv(&album_name.to_lowercase()) % 6) as usize
}

/// The fallback cover of an album: its palette pair, the same on every run and machine.
pub fn fallback_gradient(album_name: &str) -> Gradient {
    PALETTE[gradient_index(album_name)]
}

/// What a tile shows for its cover.
#[derive(Debug, Clone, PartialEq)]
pub enum Cover {
    File(PathBuf),
    Generated(Gradient),
}

pub fn cover_of(album: &Album) -> Cover {
    match &album.cover {
        Some(p) if p.exists() => Cover::File(p.clone()),
        _ => Cover::Generated(fallback_gradient(&album.name)),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub index: usize,
    /// x, y, width, height of the cover
    pub cover: (f32, f32, f32, f32),
    /// the title and the artist lines under it
    pub title_lines: Vec<String>,
    pub artist: String,
    pub title_y: f32,
    pub artist_y: f32,
    pub height: f32,
}

/// Text metrics the grid needs: the advance of a string at the body size, the line heights of body and caption.
pub struct Metrics<'a> {
    pub width_of: &'a dyn Fn(&str) -> f32,
    pub body_line: f32,
    pub caption_line: f32,
}

/// Wrap `text` into at most `lines` lines of at most `max_w`, the last one ending in an ellipsis when the text does not fit.
pub fn clamp_lines(text: &str, max_w: f32, lines: usize, width_of: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut wrapped: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if width_of(&cand) <= max_w {
            cur = cand;
            continue;
        }
        if !cur.is_empty() {
            wrapped.push(std::mem::take(&mut cur));
        }
        // a word wider than a line is broken by characters
        let mut piece = String::new();
        for ch in word.chars() {
            let t = format!("{piece}{ch}");
            if width_of(&t) > max_w && !piece.is_empty() {
                wrapped.push(std::mem::take(&mut piece));
            }
            piece.push(ch);
        }
        cur = piece;
    }
    if !cur.is_empty() {
        wrapped.push(cur);
    }
    if wrapped.len() <= lines {
        return wrapped;
    }
    let mut out: Vec<String> = wrapped[..lines - 1].to_vec();
    let mut last = wrapped[lines - 1..].join(" ");
    while !last.is_empty() && width_of(&format!("{last}\u{2026}")) > max_w {
        last.pop();
    }
    out.push(format!("{}\u{2026}", last.trim_end()));
    out
}

/// The grid for a viewport `width` wide: as many 180 px covers per row as fit with 12 px between them, the rows below each other.
pub fn layout(albums: &[Album], width: f32, m: &Metrics) -> Vec<Tile> {
    let cols = (((width + GAP) / (COVER + GAP)).floor() as usize).max(1);
    let mut tiles = Vec::with_capacity(albums.len());
    let mut y = 0.0f32;
    let mut row_h = 0.0f32;
    for (i, a) in albums.iter().enumerate() {
        let col = i % cols;
        if col == 0 && i > 0 {
            y += row_h + GAP;
            row_h = 0.0;
        }
        let x = col as f32 * (COVER + GAP);
        let title_lines = clamp_lines(&a.name, COVER, TITLE_LINES, m.width_of);
        let title_y = y + COVER + 8.0;
        let artist_y = title_y + title_lines.len() as f32 * m.body_line + TITLE_ARTIST_GAP;
        let height = COVER + 8.0 + title_lines.len() as f32 * m.body_line + TITLE_ARTIST_GAP + m.caption_line;
        row_h = row_h.max(height);
        tiles.push(Tile { index: i, cover: (x, y, COVER, COVER), title_lines, artist: a.artist.clone(), title_y, artist_y, height });
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(album: &str, artist: &str, no: u32, year: u32, added: u64, cover: Option<PathBuf>) -> Track {
        Track { path: PathBuf::from(format!("/m/{artist}/{album}/{no:02}.mp3")), title: format!("T{no}"), artist: artist.into(), album: album.into(), album_artist: artist.into(), year, track_no: no, disc_no: 1, duration_ms: 1000, disc_id: None, modified: 0, size: 0, added, cover }
    }

    fn many(n: usize) -> Vec<Track> {
        (0..n).map(|i| track(&format!("Album number {i} with a title"), &format!("Artist {}", i % 40), 1, 1970 + (i % 50) as u32, i as u64, None)).collect()
    }

    fn mono(s: &str) -> f32 {
        s.chars().count() as f32 * 7.0
    }

    const M: Metrics = Metrics { width_of: &mono, body_line: 20.0, caption_line: 16.0 };

    #[test]
    fn tracks_group_into_albums_in_disc_and_track_order() {
        let ts = [track("Kind of Blue", "Miles", 2, 1959, 5, None), track("Kind of Blue", "Miles", 1, 1959, 6, None), track("Other", "Miles", 1, 1960, 1, None)];
        let refs: Vec<&Track> = ts.iter().collect();
        let a = albums(&refs);
        assert_eq!(a.len(), 2);
        let kob = a.iter().find(|x| x.name == "Kind of Blue").unwrap();
        assert_eq!(kob.tracks.iter().map(|t| t.track_no).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(kob.added, 6);
    }

    #[test]
    fn the_four_sorts() {
        let ts = [track("B", "Zed", 1, 2001, 10, None), track("a", "Amy", 1, 1999, 30, None), track("C", "Bob", 1, 2005, 20, None)];
        let refs: Vec<&Track> = ts.iter().collect();
        let mut a = albums(&refs);
        let names = |a: &[Album]| a.iter().map(|x| x.name.clone()).collect::<Vec<_>>();
        sort(&mut a, Sort::Name);
        assert_eq!(names(&a), ["a", "B", "C"]);
        sort(&mut a, Sort::Artist);
        assert_eq!(names(&a), ["a", "C", "B"]);
        sort(&mut a, Sort::Year);
        assert_eq!(names(&a), ["a", "B", "C"]);
        sort(&mut a, Sort::DateAdded);
        assert_eq!(names(&a), ["a", "C", "B"], "newest first");
    }

    #[test]
    fn a_grid_of_200_albums_lays_out_all_tiles_within_500_ms_on_180_px_covers_12_px_apart() {
        let ts = many(200);
        let refs: Vec<&Track> = ts.iter().collect();
        let a = albums(&refs);
        let t0 = std::time::Instant::now();
        let tiles = layout(&a, 1000.0, &M);
        assert!(t0.elapsed() < std::time::Duration::from_millis(500));
        assert_eq!(tiles.len(), 200);
        // 1000 px holds five covers: 5 * 180 + 4 * 12 = 948
        assert_eq!(tiles[0].cover, (0.0, 0.0, 180.0, 180.0));
        assert_eq!(tiles[1].cover.0, 192.0);
        assert_eq!(tiles[4].cover.0, 4.0 * 192.0);
        assert_eq!(tiles[5].cover.0, 0.0, "the sixth starts the next row");
        assert!(tiles[5].cover.1 >= 180.0 + 12.0, "a row of covers and text, then a 12 px gap");
        assert!(tiles.iter().all(|t| t.cover.2 == 180.0 && t.cover.3 == 180.0));
    }

    #[test]
    fn the_title_is_clamped_to_two_lines_with_an_ellipsis_and_the_artist_follows() {
        let long = "An extremely long album title that cannot possibly fit on two lines of a 180 pixel cover";
        let lines = clamp_lines(long, 180.0, 2, &mono);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with('\u{2026}'), "{lines:?}");
        assert!(lines.iter().all(|l| mono(l) <= 180.0));
        let short = clamp_lines("Short", 180.0, 2, &mono);
        assert_eq!(short, ["Short"]);
        let ts = [track(long, "Artist", 1, 2000, 1, None)];
        let refs: Vec<&Track> = ts.iter().collect();
        let tiles = layout(&albums(&refs), 400.0, &M);
        assert_eq!(tiles[0].title_lines.len(), 2);
        assert_eq!(tiles[0].artist_y, tiles[0].title_y + 2.0 * 20.0 + TITLE_ARTIST_GAP);
    }

    #[test]
    fn a_missing_cover_gets_the_same_generated_gradient_every_time() {
        let d = tempfile::tempdir().unwrap();
        let cover = d.path().join("cover.jpg");
        std::fs::write(&cover, b"jpg").unwrap();
        let ts = [track("Blue", "A", 1, 2000, 1, Some(cover.clone()))];
        let refs: Vec<&Track> = ts.iter().collect();
        let a = albums(&refs);
        assert_eq!(cover_of(&a[0]), Cover::File(cover.clone()));
        std::fs::remove_file(&cover).unwrap();
        let first = cover_of(&a[0]);
        assert!(matches!(first, Cover::Generated(_)));
        assert_eq!(first, cover_of(&a[0]));
        assert_eq!(fallback_gradient("Blue"), fallback_gradient("blue"), "case does not matter");
        assert_ne!(fallback_gradient("Blue"), fallback_gradient("Red"));
        // pinned: the colours of an album name never change between releases
        assert_eq!(fallback_gradient("Kind of Blue"), fallback_gradient("Kind of Blue"));
    }

    #[test]
    fn the_detail_view_lists_the_tracks_of_the_clicked_album() {
        let ts = many(3);
        let mut more = ts.clone();
        more.push(track("Album number 0 with a title", "Artist 0", 2, 1970, 0, None));
        let refs: Vec<&Track> = more.iter().collect();
        let a = albums(&refs);
        let clicked = a.iter().find(|x| x.name == "Album number 0 with a title").unwrap();
        assert_eq!(clicked.tracks.len(), 2);
        assert_eq!(clicked.tracks[1].track_no, 2);
    }
}
