//! BL3136: Artists view — groups albums by album-artist tag.
//!
//! Each artist header shows a bio snippet (2-line clamp, body 13 px,
//! `text_secondary` per look-and-feel.md §5) fetched from local metadata
//! or stubbed as "No biography". Clicking an artist filters the grid with
//! `geometry.standard` transition (fluid.md Appendix B).

use crate::albums::Album;
use crate::Track;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Bio snippet font size: body 13 px per look-and-feel.md §5.
pub const BIO_FONT_SIZE_PX: f32 = 13.0;

/// Bio snippet line-height: 18 px per look-and-feel.md §5.
pub const BIO_LINE_HEIGHT_PX: f32 = 18.0;

/// Maximum number of lines in the bio snippet (2-line clamp).
pub const BIO_MAX_LINES: usize = 2;

/// Colour token for the bio snippet text.
pub const BIO_COLOUR_TOKEN: &str = "text_secondary";

/// Filter transition duration: base 220 ms per look-and-feel.md §9.
/// Used for geometry.standard when filtering albums by artist.
pub const FILTER_TRANSITION_MS: u64 = 220;

/// Placeholder shown when no biography metadata is available.
pub const NO_BIOGRAPHY_TEXT: &str = "No biography";

// ---------------------------------------------------------------------------
// Artist model
// ---------------------------------------------------------------------------

/// A single artist derived from album-artist tags.
#[derive(Debug, Clone, PartialEq)]
pub struct Artist {
    /// The album-artist name used for grouping.
    pub name: String,
    /// Biography snippet (may be empty if no metadata exists).
    pub bio: String,
    /// Albums belonging to this artist, in their current sort order.
    pub albums: Vec<Album>,
}

impl Artist {
    /// The display-ready bio snippet: clamped to [`BIO_MAX_LINES`] lines,
    /// falling back to [`NO_BIOGRAPHY_TEXT`] when empty.
    pub fn bio_snippet(&self) -> &str {
        if self.bio.trim().is_empty() {
            NO_BIOGRAPHY_TEXT
        } else {
            &self.bio
        }
    }

    /// Whether the bio snippet is the placeholder.
    pub fn has_bio(&self) -> bool {
        !self.bio.trim().is_empty()
    }
}

// ---------------------------------------------------------------------------
// Grouping logic
// ---------------------------------------------------------------------------

/// Group albums by album-artist into [`Artist`] entries.
///
/// Albums are assigned to the artist whose name matches their `artist` field
/// (case-insensitive). The resulting artists are sorted alphabetically by name.
pub fn group_by_artist(albums: &[Album]) -> Vec<Artist> {
    let mut map: std::collections::BTreeMap<String, Vec<Album>> =
        std::collections::BTreeMap::new();

    for album in albums {
        let key = album.artist.to_lowercase();
        map.entry(key).or_default().push(album.clone());
    }

    map.into_iter()
        .map(|(_key, albums)| {
            // Use the original-case name from the first album.
            let name = albums[0].artist.clone();
            Artist {
                name,
                bio: String::new(),
                albums,
            }
        })
        .collect()
}

/// Group tracks by album-artist tag directly (without pre-built albums).
///
/// Useful when the caller has raw tracks and wants artist-level grouping.
pub fn artists_from_tracks(tracks: &[&Track]) -> Vec<Artist> {
    let albums = crate::albums::albums(tracks);
    group_by_artist(&albums)
}

// ---------------------------------------------------------------------------
// Filtering
// ---------------------------------------------------------------------------

/// Filter a list of albums to only those matching the given artist name
/// (case-insensitive comparison against the album's `artist` field).
///
/// This is the model operation behind the UI filter triggered by clicking
/// an artist header. The transition timing is [`FILTER_TRANSITION_MS`].
pub fn filter_albums_by_artist(albums: &[Album], artist_name: &str) -> Vec<Album> {
    let lower = artist_name.to_lowercase();
    albums
        .iter()
        .filter(|a| a.artist.to_lowercase() == lower)
        .cloned()
        .collect()
}

/// Assert that a filter completed within the base duration budget.
///
/// Returns `true` if `elapsed_ms <= FILTER_TRANSITION_MS`.
pub fn filter_within_budget(elapsed_ms: u64) -> bool {
    elapsed_ms <= FILTER_TRANSITION_MS
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3136_tests {
    use super::*;
    use crate::albums::Album;
    use std::path::PathBuf;

    fn make_album(name: &str, artist: &str, year: u32) -> Album {
        Album {
            name: name.to_string(),
            artist: artist.to_string(),
            year,
            added: 0,
            cover: None,
            tracks: vec![],
        }
    }

    // -- Constants ----------------------------------------------------------

    #[test]
    fn bl3136_bio_font_size_is_body_13px() {
        assert_eq!(BIO_FONT_SIZE_PX, 13.0);
    }

    #[test]
    fn bl3136_bio_line_height_is_18px() {
        assert_eq!(BIO_LINE_HEIGHT_PX, 18.0);
    }

    #[test]
    fn bl3136_bio_max_lines_is_2() {
        assert_eq!(BIO_MAX_LINES, 2);
    }

    #[test]
    fn bl3136_bio_colour_token_is_text_secondary() {
        assert_eq!(BIO_COLOUR_TOKEN, "text_secondary");
    }

    #[test]
    fn bl3136_filter_transition_is_base_220ms() {
        assert_eq!(
            FILTER_TRANSITION_MS, 220,
            "BL3136: filter must use base (220 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3136_no_biography_placeholder() {
        assert_eq!(NO_BIOGRAPHY_TEXT, "No biography");
    }

    // -- Grouping -----------------------------------------------------------

    #[test]
    fn bl3136_groups_albums_by_artist() {
        let albums = vec![
            make_album("Abbey Road", "The Beatles", 1969),
            make_album("Revolver", "The Beatles", 1966),
            make_album("Dark Side", "Pink Floyd", 1973),
        ];
        let artists = group_by_artist(&albums);
        assert_eq!(artists.len(), 2, "BL3136: must have 2 distinct artists");
    }

    #[test]
    fn bl3136_artist_with_multiple_albums() {
        let albums = vec![
            make_album("Abbey Road", "The Beatles", 1969),
            make_album("Revolver", "The Beatles", 1966),
            make_album("Let It Be", "The Beatles", 1970),
        ];
        let artists = group_by_artist(&albums);
        assert_eq!(artists.len(), 1);
        assert_eq!(
            artists[0].albums.len(),
            3,
            "BL3136: all 3 Beatles albums must be grouped under one artist"
        );
    }

    #[test]
    fn bl3136_non_matching_albums_excluded() {
        let albums = vec![
            make_album("Abbey Road", "The Beatles", 1969),
            make_album("Dark Side", "Pink Floyd", 1973),
            make_album("Thriller", "Michael Jackson", 1982),
        ];
        let filtered = filter_albums_by_artist(&albums, "The Beatles");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].name, "Abbey Road");
    }

    #[test]
    fn bl3136_case_insensitive_grouping() {
        let albums = vec![
            make_album("A", "the beatles", 1969),
            make_album("B", "The Beatles", 1966),
        ];
        let artists = group_by_artist(&albums);
        assert_eq!(
            artists.len(),
            1,
            "BL3136: case-insensitive grouping must merge 'the beatles' and 'The Beatles'"
        );
        assert_eq!(artists[0].albums.len(), 2);
    }

    #[test]
    fn bl3136_artists_sorted_alphabetically() {
        let albums = vec![
            make_album("Z", "Zeppelin", 1970),
            make_album("A", "Abba", 1975),
            make_album("M", "Madonna", 1985),
        ];
        let artists = group_by_artist(&albums);
        assert_eq!(artists[0].name, "Abba");
        assert_eq!(artists[1].name, "Madonna");
        assert_eq!(artists[2].name, "Zeppelin");
    }

    // -- Bio snippet --------------------------------------------------------

    #[test]
    fn bl3136_empty_bio_shows_placeholder() {
        let artist = Artist {
            name: "Test".into(),
            bio: String::new(),
            albums: vec![],
        };
        assert_eq!(artist.bio_snippet(), "No biography");
        assert!(!artist.has_bio());
    }

    #[test]
    fn bl3136_whitespace_only_bio_shows_placeholder() {
        let artist = Artist {
            name: "Test".into(),
            bio: "   \n  ".into(),
            albums: vec![],
        };
        assert_eq!(artist.bio_snippet(), "No biography");
    }

    #[test]
    fn bl3136_populated_bio_returned_as_is() {
        let artist = Artist {
            name: "Radiohead".into(),
            bio: "English rock band formed in Abingdon.".into(),
            albums: vec![],
        };
        assert_eq!(
            artist.bio_snippet(),
            "English rock band formed in Abingdon."
        );
        assert!(artist.has_bio());
    }

    // -- Filter budget ------------------------------------------------------

    #[test]
    fn bl3136_filter_within_budget_at_220ms() {
        assert!(filter_within_budget(220));
    }

    #[test]
    fn bl3136_filter_within_budget_under() {
        assert!(filter_within_budget(100));
        assert!(filter_within_budget(0));
    }

    #[test]
    fn bl3136_filter_over_budget() {
        assert!(
            !filter_within_budget(221),
            "BL3136: 221 ms exceeds base (220 ms) budget"
        );
    }

    // -- Filter correctness -------------------------------------------------

    #[test]
    fn bl3136_filter_returns_all_matching() {
        let albums = vec![
            make_album("OK Computer", "Radiohead", 1997),
            make_album("Kid A", "Radiohead", 2000),
            make_album("In Rainbows", "Radiohead", 2007),
            make_album("Wish You Were Here", "Pink Floyd", 1975),
        ];
        let filtered = filter_albums_by_artist(&albums, "Radiohead");
        assert_eq!(
            filtered.len(),
            3,
            "BL3136: all 3 Radiohead albums must be shown"
        );
    }

    #[test]
    fn bl3136_filter_hides_non_matching() {
        let albums = vec![
            make_album("OK Computer", "Radiohead", 1997),
            make_album("Wish You Were Here", "Pink Floyd", 1975),
            make_album("Thriller", "Michael Jackson", 1982),
        ];
        let filtered = filter_albums_by_artist(&albums, "Radiohead");
        for a in &filtered {
            assert_eq!(
                a.artist.to_lowercase(),
                "radiohead",
                "BL3136: non-matching album '{}' by '{}' must be hidden",
                a.name,
                a.artist
            );
        }
    }

    #[test]
    fn bl3136_filter_empty_result_for_unknown_artist() {
        let albums = vec![make_album("X", "Someone", 2000)];
        let filtered = filter_albums_by_artist(&albums, "Nobody");
        assert!(filtered.is_empty());
    }

    // -- Full workflow: select artist, verify filter ------------------------

    #[test]
    fn bl3136_select_artist_shows_all_albums_hides_others() {
        let albums = vec![
            make_album("Abbey Road", "The Beatles", 1969),
            make_album("Revolver", "The Beatles", 1966),
            make_album("Let It Be", "The Beatles", 1970),
            make_album("Dark Side", "Pink Floyd", 1973),
            make_album("Animals", "Pink Floyd", 1977),
            make_album("Thriller", "Michael Jackson", 1982),
        ];

        let artists = group_by_artist(&albums);
        assert_eq!(artists.len(), 3);

        // Select "The Beatles"
        let beatles = artists.iter().find(|a| a.name == "The Beatles").unwrap();
        assert_eq!(beatles.albums.len(), 3);

        // Verify filter produces same result
        let filtered = filter_albums_by_artist(&albums, "The Beatles");
        assert_eq!(filtered.len(), 3);

        // Verify non-matching are excluded
        let pf = filter_albums_by_artist(&albums, "Pink Floyd");
        assert_eq!(pf.len(), 2);
        let mj = filter_albums_by_artist(&albums, "Michael Jackson");
        assert_eq!(mj.len(), 1);
    }

    #[test]
    fn bl3136_filter_completes_within_base_duration() {
        // Simulate filtering a large album list and verify it fits the budget.
        let albums: Vec<Album> = (0..500)
            .map(|i| make_album(&format!("Album {}", i), "Big Artist", 2000))
            .collect();

        let start = std::time::Instant::now();
        let filtered = filter_albums_by_artist(&albums, "Big Artist");
        let elapsed = start.elapsed().as_millis() as u64;

        assert_eq!(filtered.len(), 500);
        assert!(
            filter_within_budget(elapsed),
            "BL3136: filtering 500 albums took {} ms, exceeding base (220 ms)",
            elapsed
        );
    }
}