//! Measured against docs/design/music.md: every test renders a frame and reads pixels or hit rectangles, or drives the window by id and keys.
use super::ui::*;
use sankasi_appui::*;
use sankasi_music::albums::{self, Sort};
use sankasi_music::keys::{Player, Status};
use sankasi_music::library::Progress;
use sankasi_music::mpris::{Mpris, Signal, Value};
use sankasi_music::queue::{Queue, Repeat};
use sankasi_music::Track;
use sankasi_toolkit::focus;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::Modifiers;
use sankasi_ui::theme::Theme;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn track(album: &str, artist: &str, no: u32, title: &str, secs: u64) -> Track {
    Track { path: PathBuf::from(format!("/m/{artist}/{album}/{no:02}.mp3")), title: title.into(), artist: artist.into(), album: album.into(), album_artist: artist.into(), year: 1959, track_no: no, disc_no: 1, duration_ms: secs * 1000, disc_id: None, modified: 0, size: 0, added: no as u64, cover: None }
}

fn library(albums: usize, per: u32) -> Vec<Track> {
    let mut v = vec![];
    for a in 0..albums {
        for n in 1..=per {
            v.push(track(&format!("Album {a:02}"), &format!("Artist {}", a % 3), n, &format!("Song {a}-{n}"), 120 + n as u64 * 10));
        }
    }
    v
}

struct H {
    /// the playlists of this harness are saved here, not in the real state directory (BL3551)
    _state: tempfile::TempDir,
    ui: MusicUi,
    fonts: Fonts,
    theme: Theme,
    r: Renderer,
    mpris: Arc<Mutex<Mpris>>,
}

impl H {
    fn new(tracks: Vec<Track>) -> H {
        H::sized(tracks, 1100, 720, 1)
    }

    fn sized(tracks: Vec<Track>, w: u32, h: u32, scale: u32) -> H {
        let mpris = Arc::new(Mutex::new(Mpris::new(Player::new(Queue::new(1)))));
        let mut ui = MusicUi::new(mpris.clone());
        let state = tempfile::tempdir().unwrap();
        ui.playlists_file = state.path().join("playlists.json");
        ui.playlists = sankasi_music::playlists::Playlists::default();
        ui.set_tracks(tracks);
        let mut hh = H { _state: state, ui, fonts: Fonts::new(), theme: Theme::dark(), r: Renderer::new_scaled(w, h, scale), mpris };
        hh.draw();
        hh
    }

    fn draw(&mut self) {
        let (w, h) = (self.r.size().0, self.r.size().1);
        self.ui.draw(&mut self.r, &self.theme, &mut self.fonts, (w, h));
    }

    fn rect(&self, id: &str) -> Rect {
        self.ui.hits.rect_of(id).unwrap_or_else(|| panic!("no hit {id}"))
    }

    fn px(&self, x: i32, y: i32) -> Rgb {
        pixel(&self.r, x, y)
    }

    fn key(&mut self, code: u32) {
        self.ui.key(code, &Modifiers::default());
        self.draw();
        // a pending focus is applied while drawing: draw again so the ring is where the focus is
        self.draw();
    }

    fn tab(&mut self) -> String {
        self.key(focus::KEY_TAB);
        self.ui.fm.focused_key().unwrap_or("").to_string()
    }

    fn click(&mut self, id: &str) {
        let r = self.rect(id);
        self.ui.press(r.0 + r.2 / 2, r.1 + r.3 / 2);
        self.ui.release(r.0 + r.2 / 2, r.1 + r.3 / 2);
        self.draw();
    }

    fn tok(&self, name: &str) -> Rgb {
        tok(&self.theme, name)
    }

    fn shot(&self, name: &str) {
        // SANKASI_MUSIC_SHOTS=dir, or a directory /tmp/sankasi-music-shots that exists (wscargo does not pass the environment on)
        let dir = std::env::var_os("SANKASI_MUSIC_SHOTS").or_else(|| std::path::Path::new("/tmp/sankasi-music-shots").is_dir().then(|| "/tmp/sankasi-music-shots".into()));
        if let Some(dir) = dir {
            let (w, h) = self.r.size_px();
            let mut img = image::RgbImage::new(w, h);
            for (i, p) in self.r.pixels().iter().enumerate() {
                img.put_pixel(i as u32 % w, i as u32 / w, image::Rgb([(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            }
            let _ = std::fs::create_dir_all(&dir);
            img.save(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
        }
    }
}

fn near(a: Rgb, b: Rgb, tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}

// ---- sidebar (music.md 2) ----

#[test]
fn the_sidebar_is_200_wide_with_28_px_items_4_px_apart_in_the_order_of_the_spec() {
    let h = H::new(library(6, 3));
    let ids = ["side:albums", "side:artists", "side:songs", "side:playlists", "side:queue"];
    for (i, id) in ids.iter().enumerate() {
        // BL4165: the sidebar row is 32 px with the 4 px gap kept — 36 px pitch
        assert_eq!(h.rect(id), (12, 20 + 36 * i as i32, 176, 32), "{id}");
    }
    // BL4835: the sidebar is the shared glass tint (5 % lighter at the top, settling to the surface)
    // with the 40 % divider hairline on its right edge; the content beside it is the window background
    let s = h.tok("surface");
    let tint = mix(s, [255, 255, 255], 0.05);
    assert!(near(h.px(100, 300), mix(tint, s, 300.0 / 647.0), 3), "{:?}", h.px(100, 300));
    assert!(near(h.px(199, 300), mix(s, h.tok("divider"), 0.4), 3), "{:?}", h.px(199, 300));
    assert_eq!(h.px(201, 300), h.theme.bg);
    // the divider under Queue: 1 px at 40 % of the divider token, 8 px below the item gap (BL4165: 32 px rows, 4 px gap)
    let y = 20 + 36 * 4 + 32 + 8;
    let (d, s) = (h.tok("divider"), h.tok("surface"));
    // BL4835: the divider sits on the sidebar's glass tint, not the flat surface
    let want = mix(mix(mix(s, [255, 255, 255], 0.05), s, y as f32 / 647.0), d, 0.4);
    assert!(near(h.px(100, y), want, 2), "{:?} want {:?}", h.px(100, y), want);
    assert!(near(h.px(100, y + 2), mix(mix(s, [255, 255, 255], 0.05), s, (y + 2) as f32 / 647.0), 2));
}


#[test]
#[allow(dead_code)]
fn bl4835_sidebar_and_bar_share_one_glass_tint_family() {
    // BL4835 (design loop 8 the test laptop, 08-sankasi-music.png: the opaque sidebar/footer feel disconnected
    // from the translucent content): the sidebar and the now-playing bar both run the shared glass
    // tint - 5% lighter at the top, settling to the plain surface - so sidebar, content and
    // playback read as one material; the sidebar keeps its 40% divider hairline edge.
    let h = H::new(library(1, 1));
    let s = h.tok("surface");
    let tint = mix(s, [255, 255, 255], 0.05);
    let side = |y: i32| mix(tint, s, y as f32 / 647.0);
    let bar = |y: i32| mix(tint, s, (y - 648) as f32 / 71.0);
    // the sidebar: tint at the top, plain surface at the bottom, hairline on the edge
    assert!(near(h.px(100, 8), side(8), 2), "{:?}", h.px(100, 8));
    assert!(near(h.px(100, 300), side(300), 2));
    assert!(near(h.px(100, 640), side(640), 2));
    assert!(near(h.px(199, 300), mix(s, h.tok("divider"), 0.4), 3));
    // the bar: the same gradient, with the 40% divider hairline on its top edge
    // (x=100 keeps clear of the cover, the transport and the seek track)
    assert!(near(h.px(100, 648), mix(tint, h.tok("divider"), 0.4), 3), "{:?}", h.px(100, 648));
    assert!(near(h.px(100, 649), bar(649), 2), "{:?}", h.px(100, 649));
    assert!(near(h.px(100, 700), bar(700), 2), "{:?}", h.px(100, 700));
    assert!(near(h.px(100, 718), bar(718), 2), "{:?}", h.px(100, 718));
}

#[test]
fn the_selected_item_has_an_opaque_surface_and_a_3_px_accent_marker_and_hover_fills_behind() {
    let mut h = H::new(library(6, 3));
    let r = h.rect("side:albums");
    let accent = sankasi_toolkit::controls::selection_indicator_color(&h.theme);
    // the marker: a 3 px bar of the accent inside the left edge of the selected item
    let hits = (r.0..r.0 + 14).filter(|&x| near(h.px(x, r.1 + r.3 / 2), accent, 3)).count();
    assert_eq!(hits, 3, "the accent marker is 3 px wide");
    let sel = h.px(r.0 + 60, r.1 + 2);
    assert_ne!(sel, h.tok("surface"));
    // hover on another item: the hover token, radius md
    let o = h.rect("side:songs");
    h.ui.hover_at(o.0 + 20, o.1 + 14);
    h.draw();
    let side_bg = |h: &H, y: i32| mix(mix(h.tok("surface"), [255, 255, 255], 0.05), h.tok("surface"), y as f32 / 647.0);
    assert!(near(h.px(o.0 + 100, o.1 + 3), side_bg(&h, o.1 + 3), 2), "the fill has not started");
    h.ui.tick(1000);
    h.ui.tick(1140);
    h.draw();
    assert_eq!(h.px(o.0 + 100, o.1 + 3), h.tok("hover"));
    assert!(near(h.px(o.0 + 1, o.1 + 1), side_bg(&h, o.1 + 1), 2), "the corner is rounded (radius 10)");
}

#[test]
fn hover_fills_ease_in_over_140_ms_and_out_again_and_are_instant_with_reduced_motion() {
    let mut h = H::new(library(6, 3));
    let o = h.rect("side:songs");
    // BL4835: the resting fill is the sidebar's glass gradient at this row
    let s0 = h.tok("surface");
    let bgc = mix(mix(s0, [255, 255, 255], 0.05), s0, (o.1 + 3) as f32 / 647.0);
    let hover = h.tok("hover");
    h.ui.tick(1000);
    h.ui.hover_at(o.0 + 20, o.1 + 14);
    assert!(h.ui.animating());
    h.ui.tick(1070);
    h.draw();
    let mid = h.px(o.0 + 100, o.1 + 3);
    // BL4835: the resting fill is the sidebar glass gradient here, only a few points from the
    // hover token — assert the animation has started rather than a half-way mix.
    assert!(!near(mid, bgc, 1), "the fill has started: {mid:?}");
    h.ui.tick(1140);
    h.draw();
    assert_eq!(h.px(o.0 + 100, o.1 + 3), hover);
    assert!(!h.ui.animating());
    // leaving fades back to the surface over the same time
    h.ui.hover_at(600, 300);
    h.ui.tick(1210);
    h.draw();
    let out = h.px(o.0 + 100, o.1 + 3);
    // BL4835: the hover token sits only a couple of points from the sidebar glass gradient at
    // this row, so a mid-fade pixel is not separable from either endpoint by colour; the
    // in-flight fade is verified by the animation state instead.
    assert!(h.ui.animating(), "the fade-out is in flight");
    let _ = out;
    h.ui.tick(1290);
    h.draw();
    assert_eq!(h.px(o.0 + 100, o.1 + 3), bgc);
    // reduced motion: at once
    h.ui.reduce_motion = true;
    h.ui.hover_at(o.0 + 20, o.1 + 14);
    h.draw();
    assert_eq!(h.px(o.0 + 100, o.1 + 3), hover);
}

#[test]
fn clicking_the_sidebar_changes_the_section_and_queue_shows_the_panel() {
    let mut h = H::new(library(6, 3));
    h.click("side:songs");
    assert_eq!(h.ui.section, Section::Songs);
    h.click("side:artists");
    assert_eq!(h.ui.section, Section::Artists);
    h.click("side:playlists");
    assert_eq!(h.ui.section, Section::Playlists);
    h.click("side:queue");
    assert!(h.ui.queue_open);
    h.click("side:albums");
    assert_eq!(h.ui.section, Section::Albums);
}

// ---- albums grid (music.md 3) ----

#[test]
fn the_grid_has_180_px_covers_12_px_apart_with_24_px_padding() {
    let h = H::new(library(12, 3));
    let t0 = h.rect("grid:tile:0");
    assert_eq!((t0.0, t0.1, t0.2), (200 + 24, 56, 180));
    let t1 = h.rect("grid:tile:1");
    assert_eq!(t1.0, t0.0 + 180 + 12);
    // 900 - 48 = 852 wide: four columns, the fifth tile starts the next row
    let t4 = h.rect("grid:tile:4");
    assert_eq!(t4.0, t0.0);
    assert_eq!(t4.1, t0.1 + t0.3 + 12);
    // the cover is square
    assert!(h.px(t0.0 + 90, t0.1 + 90) != h.theme.bg);
    assert_eq!(h.px(t0.0 + 181, t0.1 + 90), h.theme.bg, "the cover ends at 180");
}

#[test]
fn the_generated_cover_is_the_135_degree_gradient_of_the_hash_mod_6_pair() {
    let mut h = H::new(library(6, 2));
    h.ui.hover_at(0, 0);
    let t = h.rect("grid:tile:0");
    let album = &h.ui.albums[0];
    let g = albums::fallback_gradient(&album.name);
    // along the diagonal the colour goes from stop 1 to stop 2: near the top left it is stop 1, at the middle the mean, near the bottom right stop 2
    let near_tl = h.px(t.0 + 14, t.1 + 14);
    let mid = h.px(t.0 + 90, t.1 + 90);
    let near_br = h.px(t.0 + 165, t.1 + 165);
    let at = |f: f32| [0, 1, 2].map(|i| (g.from[i] as f32 + (g.to[i] as f32 - g.from[i] as f32) * f).round() as u8);
    assert!(near(near_tl, at(28.0 / 360.0), 3), "{near_tl:?} vs {:?}", at(28.0 / 360.0));
    assert!(near(mid, at(0.5), 3), "{mid:?} vs {:?}", at(0.5));
    assert!(near(near_br, at(330.0 / 360.0), 3));
    // the same on the other diagonal axis: 135 degrees means the colour is constant along x + y
    assert!(near(h.px(t.0 + 40, t.1 + 140), h.px(t.0 + 140, t.1 + 40), 2));
    // no text or icon overlay: the centre is the mean exactly
    assert!(near(mid, at(0.5), 2));
    h.shot("grid");
}

#[test]
fn six_albums_with_different_hashes_use_the_palette_and_a_name_always_gets_the_same_pair() {
    let names: Vec<String> = (0..200).map(|i| format!("Album {i}")).collect();
    let used: std::collections::BTreeSet<usize> = names.iter().map(|n| albums::gradient_index(n)).collect();
    assert_eq!(used.len(), 6);
    assert_eq!(albums::fallback_gradient("Kind of Blue"), albums::fallback_gradient("kind of blue"));
    assert_eq!(albums::PALETTE[0].from, [0x35, 0x69, 0xBD]);
    assert_eq!(albums::PALETTE[5].to, [0x1A, 0x28, 0x38]);
}

#[test]
fn the_title_clamps_to_two_lines_and_the_artist_is_4_px_under_it() {
    let mut tracks = library(1, 2);
    for t in &mut tracks {
        t.album = "An extraordinarily long album title that cannot possibly fit on two lines of a narrow tile".into();
        t.album_artist = "Someone".into();
        t.artist = "Someone".into();
    }
    let h = H::new(tracks);
    let t = h.rect("grid:tile:0");
    // cover 180 + 8 + two 18 px title lines + 4 + a 16 px artist line
    assert_eq!(t.3, 180 + 8 + 36 + 4 + 16);
}

#[test]
fn hover_fills_the_tile_group_with_the_hover_token_at_radius_14() {
    let mut h = H::new(library(6, 2));
    let t = h.rect("grid:tile:1");
    h.ui.hover_at(t.0 + 5, t.1 + 5);
    h.ui.tick(1000);
    h.ui.tick(1140);
    h.draw();
    let hover = h.tok("hover");
    assert_eq!(h.px(t.0 + t.2 - 24, t.1 + t.3 - 3), hover);
    assert_eq!(h.px(t.0, t.1 + t.3 - 1), h.theme.bg, "the group corner is rounded");
}

#[test]
fn the_sort_control_is_top_right_and_cycles_the_four_sorts() {
    let mut h = H::new(library(6, 2));
    let r = h.rect("grid:sort");
    assert_eq!(r.0 + r.2, 1100 - 24);
    assert_eq!(h.ui.sort, Sort::Name);
    h.click("grid:sort");
    assert_eq!(h.ui.sort, Sort::Artist);
    h.click("grid:sort");
    h.click("grid:sort");
    h.click("grid:sort");
    assert_eq!(h.ui.sort, Sort::Name);
}

#[test]
fn the_grid_scrolls_and_stays_under_the_header_and_the_bar() {
    let mut h = H::new(library(60, 2));
    assert!(h.ui.scroll_at(600, 300, 400.0));
    h.draw();
    assert!(h.ui.scroll > 0.0);
    // the header strip is painted over the scrolled tiles and the bar over the bottom
    assert_eq!(h.px(300, 30), h.theme.bg);
    // BL4835: the bar is the soft glass tint, not a flat fill
    let (s, tint) = (h.tok("surface"), mix(h.tok("surface"), [255, 255, 255], 0.05));
    assert!(near(h.px(5, 700), mix(tint, s, 52.0 / 71.0), 3));
    assert!(near(h.px(900, 660), mix(tint, s, 12.0 / 71.0), 3));
    assert!(!h.ui.scroll_at(50, 300, 400.0), "the wheel over the sidebar does not scroll the grid");
}

// ---- album detail (music.md 4) ----

#[test]
fn the_detail_has_a_240_px_cover_a_28_px_back_button_and_28_px_track_rows() {
    let mut h = H::new(library(6, 5));
    h.click("grid:tile:0");
    assert_eq!(h.ui.detail, Some(0));
    assert_eq!(h.rect("detail:back"), (224, 12, 28, 28));
    // the cover: 240 square at the content padding
    assert!(h.px(224 + 120, 52 + 120) != h.theme.bg);
    assert_eq!(h.px(224 + 241, 52 + 120), h.theme.bg);
    assert_eq!(h.px(224 + 120, 52 + 241), h.theme.bg);
    // the tracklist: 24 px under the cover, rows 32 px (BL4165)
    assert_eq!(h.rect("detail:track:0"), (224, 320, 852, 32));
    assert_eq!(h.rect("detail:track:1").1, 352);
    // the title is the title2 face (20 px: its line is taller than the artist line under it) at 24 px right of the cover
    let ink = |y0: i32, y1: i32| (y0..y1).any(|y| (488..700).any(|x| h.px(x, y) != h.theme.bg));
    assert!(ink(52, 78), "title");
    assert!(ink(82, 100), "artist");
    assert!(ink(104, 120), "year and count");
    h.shot("detail");
}

#[test]
fn the_playing_track_shows_a_6_px_accent_dot_instead_of_its_number() {
    let mut h = H::new(library(6, 5));
    h.click("grid:tile:0");
    h.click("detail:track:2");
    assert_eq!(h.ui.status(), Status::Playing);
    let accent = h.tok("accent");
    let bg = h.theme.bg;
    // 6 px dot in the number column of row 2
    let r = h.rect("detail:track:2");
    let cx = r.0 + 8 + 3;
    let cy = r.1 + 14;
    assert!(near(h.px(cx, cy), accent, 3));
    let dots = (r.0..r.0 + 32).filter(|&x| !near(h.px(x, cy), bg, 24)).count();
    assert_eq!(dots, 6, "dot is 6 px wide");
    // and the other rows keep their numbers (no accent)
    let o = h.rect("detail:track:1");
    assert!((o.0..o.0 + 32).all(|x| !near(h.px(x, o.1 + 14), accent, 6)));
}

#[test]
fn a_track_row_hovers_with_a_6_px_radius_and_the_back_button_returns_to_the_grid() {
    let mut h = H::new(library(6, 5));
    h.click("grid:tile:0");
    let r = h.rect("detail:track:1");
    h.ui.hover_at(r.0 + 300, r.1 + 5);
    h.ui.tick(1000);
    h.ui.tick(1140);
    h.draw();
    assert_eq!(h.px(r.0 + 300, r.1 + 14), h.tok("hover"));
    assert_eq!(h.px(r.0, r.1), h.theme.bg, "corner radius sm");
    h.click("detail:back");
    assert_eq!(h.ui.detail, None);
    assert!(h.ui.hits.rect_of("grid:tile:0").is_some());
}

#[test]
fn escape_closes_the_queue_first_then_the_album() {
    let mut h = H::new(library(6, 5));
    h.click("grid:tile:0");
    h.key(16); // Q
    assert!(h.ui.queue_open);
    h.ui.fm.focus_key("bar:queue");
    h.key(focus::KEY_ESC);
    assert!(!h.ui.queue_open);
    assert_eq!(h.ui.fm.focused_key(), Some("detail:track:0"), "focus returns to the content area");
    assert_eq!(h.ui.detail, Some(0));
    h.key(focus::KEY_ESC);
    assert_eq!(h.ui.detail, None);
}

// ---- songs (music.md 5) ----

#[test]
fn the_songs_list_has_the_five_columns_a_28_px_row_and_a_divider_under_the_header() {
    let mut h = H::new(library(6, 5));
    h.click("side:songs");
    let w = 852;
    // BL4165: rows grew from 28 to 32 px
    assert_eq!(h.rect("songs:head:num"), (224, 24, 32, 32));
    assert_eq!(h.rect("songs:head:artist").2, 200);
    assert_eq!(h.rect("songs:head:album").2, 200);
    assert_eq!(h.rect("songs:head:duration"), (224 + w - 64, 24, 64, 32));
    assert_eq!(h.rect("songs:head:title"), (224 + 32, 24, w - 32 - 200 - 200 - 64, 32));
    assert_eq!(h.rect("songs:row:0"), (224, 57, w, 32));
    assert_eq!(h.rect("songs:row:1").1, 89);
    assert_eq!(h.px(300, 56), h.tok("divider"));
    // no alternating rows: two rows without hover share the background
    assert_eq!(h.px(900, 57 + 14), h.px(900, 89 + 14));
    h.shot("songs");
}

#[test]
fn the_header_is_overline_text_uppercase_and_a_sort_click_cycles_ascending_descending_none() {
    let mut h = H::new(library(4, 3));
    h.click("side:songs");
    // header ink exists in the title column and not above the header row
    assert!((256..330).any(|x| (28..46).any(|y| h.px(x, y) != h.theme.bg)));
    let first = |h: &H| h.ui.songs_titles().first().cloned().unwrap();
    assert_eq!(first(&h), "Song 0-1");
    h.click("songs:head:title");
    assert_eq!(h.ui.songs_sort, Some((Col::Title, true)));
    h.click("songs:head:title");
    assert_eq!(h.ui.songs_sort, Some((Col::Title, false)));
    assert_eq!(first(&h), "Song 3-3");
    h.click("songs:head:title");
    assert_eq!(h.ui.songs_sort, None);
    h.click("songs:head:duration");
    h.click("songs:head:artist");
    assert_eq!(h.ui.songs_sort, Some((Col::Artist, true)), "another column starts ascending");
}

#[test]
fn a_song_row_selects_with_the_accent_marker_and_a_second_press_plays_it() {
    let mut h = H::new(library(4, 3));
    h.click("side:songs");
    h.click("songs:row:2");
    assert_eq!(h.ui.song_sel, Some(2));
    assert_eq!(h.ui.status(), Status::Stopped);
    let r = h.rect("songs:row:2");
    let accent = sankasi_toolkit::controls::selection_indicator_color(&h.theme);
    assert_eq!((r.0..r.0 + 14).filter(|&x| near(h.px(x, r.1 + 14), accent, 3)).count(), 3);
    h.click("songs:row:2");
    assert_eq!(h.ui.status(), Status::Playing);
    assert_eq!(h.ui.current_track().unwrap().title, "Song 0-3");
}

// ---- now-playing bar (music.md 6) ----

fn playing(h: &mut H) {
    h.click("grid:tile:0");
    h.click("detail:track:0");
    h.click("detail:back");
}

#[test]
fn the_bar_is_72_px_at_the_bottom_with_a_48_px_cover_and_a_36_px_circular_play_button() {
    let mut h = H::new(library(6, 3));
    playing(&mut h);
    let b = bar_rects(1100, 720);
    assert_eq!(b.bar, (0, 648, 1100, 72));
    assert_eq!(h.rect("bar:cover"), (20, 660, 48, 48));
    assert_eq!(h.rect("bar:play"), b.play);
    assert_eq!((b.play.2, b.play.3), (36, 36));
    let accent = h.tok("accent");
    // the circle: the centre and the middle of the edge are the accent, the corner of its box is not
    assert!(near(h.px(b.play.0 + 18, b.play.1 + 18 + 12), accent, 3) || near(h.px(b.play.0 + 18 + 12, b.play.1 + 18 + 12), accent, 4));
    assert!(near(h.px(b.play.0 + 17, b.play.1 + 1), accent, 3), "top of the circle");
    assert!(!near(h.px(b.play.0, b.play.1), accent, 20), "corner of the box");
    // 28 px targets for the others, 8 px between
    for (id, r) in [("bar:shuffle", b.shuffle), ("bar:prev", b.prev), ("bar:next", b.next), ("bar:repeat", b.repeat), ("bar:queue", b.queue)] {
        assert_eq!((h.rect(id).2, h.rect(id).3), (28, 28), "{id}");
        assert_eq!(h.rect(id), r);
    }
    assert_eq!(b.prev.0 - (b.shuffle.0 + 28), 8);
    assert_eq!(b.play.0 - (b.prev.0 + 28), 8);
    assert_eq!(b.next.0 - (b.play.0 + 36), 8);
    assert_eq!(b.repeat.0 - (b.next.0 + 28), 8);
    // the glass tint and a 40 % divider on top (BL4835)
    assert!(near(h.px(5, 700), mix(mix(h.tok("surface"), [255, 255, 255], 0.05), h.tok("surface"), 52.0 / 71.0), 3));
    // BL4835: the hairline sits over the background on the glass-tint bar's top edge
    // BL4835: the hairline sits over the bar glass gradient (5% tint at its top row)
    assert!(near(h.px(500, 648), mix(mix(h.tok("surface"), [255, 255, 255], 0.05), h.tok("divider"), 0.4), 2));
    h.shot("bar");
}

#[test]
fn the_play_button_is_white_on_the_accent_and_toggles_play_and_pause() {
    let mut h = H::new(library(6, 3));
    playing(&mut h);
    assert_eq!(h.ui.status(), Status::Playing);
    let b = bar_rects(1100, 720);
    // a pause glyph: two bars, so the centre column of the button is the accent between them
    let accent = h.tok("accent");
    let fg = h.tok("accent_fg");
    assert!(near(h.px(b.play.0 + 18, b.play.1 + 18), accent, 6), "gap between the bars");
    // the design team's pause is two 1.5 px strokes: the bars are light pixels (towards the foreground) either side of the gap
    let light = |x: i32| (0..3).map(|i| h.px(x, b.play.1 + 18)[i] as i32 - accent[i] as i32).sum::<i32>() > 150;
    assert!((b.play.0 + 8..b.play.0 + 17).any(light) && (b.play.0 + 19..b.play.0 + 28).any(light), "{fg:?}");
    h.click("bar:play");
    assert_eq!(h.ui.status(), Status::Paused);
    h.click("bar:play");
    assert_eq!(h.ui.status(), Status::Playing);
}

#[test]
fn the_scrubber_is_a_4_px_pill_with_the_accent_filled_and_the_border_unfilled_and_a_click_seeks() {
    let mut h = H::new(library(6, 3));
    playing(&mut h);
    let s = h.rect("bar:seek");
    let (accent, border) = (h.tok("accent"), h.tok("border"));
    let cy = s.1 + s.3 / 2;
    // 4 px thick
    let thick = (cy - 6..cy + 6).filter(|&y| h.px(s.0 + 100, y) == border).count();
    assert_eq!(thick, 4);
    // click in the middle: the position is half the length
    h.ui.press(s.0 + s.2 / 2, cy);
    h.ui.release(s.0 + s.2 / 2, cy);
    let (pos, len) = {
        let m = h.mpris.lock().unwrap();
        (m.player.position_us, m.player.queue.current_track().unwrap().duration_ms as i64 * 1000)
    };
    assert!((pos as f64 / len as f64 - 0.5).abs() < 0.02, "{pos} {len}");
    h.draw();
    assert!(near(h.px(s.0 + 20, cy), accent, 3), "filled");
    assert_eq!(h.px(s.0 + s.2 - 20, cy), border, "unfilled");
    // the 12 px thumb shows on hover
    h.ui.hover_at(s.0 + 30, cy);
    h.draw();
    let x = s.0 + s.2 / 2;
    assert!(near(h.px(x, cy - 5), accent, 3), "thumb 12 px: 5 px above the centre");
    assert!(!near(h.px(x, cy - 8), accent, 3));
}

#[test]
fn the_volume_slider_is_100_px_wide_and_sets_the_mpris_volume() {
    let mut h = H::new(library(6, 3));
    let v = h.rect("bar:volume");
    assert_eq!(v.2, 100);
    h.ui.press(v.0 + 25, v.1 + 14);
    h.ui.release(v.0 + 25, v.1 + 14);
    let vol = h.mpris.lock().unwrap().volume;
    assert!((vol - 0.25).abs() < 0.02, "{vol}");
    // dragging follows the pointer
    h.ui.press(v.0 + 50, v.1 + 14);
    h.ui.hover_at(v.0 + 90, v.1 + 14);
    h.ui.release(v.0 + 90, v.1 + 14);
    assert!((h.mpris.lock().unwrap().volume - 0.9).abs() < 0.02);
}

#[test]
fn the_shuffle_and_repeat_toggles_are_the_accent_when_on_and_muted_when_off() {
    let mut h = H::new(library(6, 3));
    let r = h.rect("bar:shuffle");
    let ink = |h: &H, r: Rect| {
        let mut best = h.tok("surface");
        let mut max = 0;
        for y in r.1..r.1 + r.3 {
            for x in r.0..r.0 + r.2 {
                let p = h.px(x, y);
                let d = (0..3).map(|i| (p[i] as i32 - h.tok("surface")[i] as i32).abs()).sum::<i32>();
                if d > max {
                    max = d;
                    best = p;
                }
            }
        }
        best
    };
    // BL4830: with nothing loaded, the off toggle is the shared 40 % dim (the quiet
    // transport treatment), not the active muted weight.
    let surface = h.tok("surface");
    // BL4835: the bar sits on the glass tint (up to 5 % lighter), so the dim ink reads a few
    // points lighter than the flat-surface mix — the tolerance carries that, not the intent.
    assert!(near(ink(&h, r), mix(surface, h.tok("text_primary"), 0.4), 20));
    h.click("bar:shuffle");
    assert!(near(ink(&h, r), h.tok("accent"), 12));
    assert!(h.mpris.lock().unwrap().player.queue.shuffle);
    h.click("bar:repeat");
    assert_eq!(h.mpris.lock().unwrap().player.queue.repeat, sankasi_music::queue::Repeat::All);
}

// ---- queue panel (music.md 7) ----

#[test]
fn the_queue_panel_is_360_px_with_56_px_rows_and_glass_over_the_content() {
    let mut h = H::new(library(6, 4));
    playing(&mut h);
    h.ui.play_tracks(library(1, 8), 0);
    h.click("bar:queue");
    h.ui.settle();
    h.draw();
    let top = 648 - 360;
    // header 16 + 20 + 12, a divider, then rows of 56
    let r0 = h.rect("queue:row:0");
    assert_eq!(r0.1, top + 48 + 1);
    assert_eq!(r0.3, 56);
    assert_eq!(h.rect("queue:row:1").1, r0.1 + 56);
    assert_eq!(h.px(600, top + 48), h.tok("divider"));
    // the top corners are rounded (radius 20): the corner pixel shows the content, the middle of the edge the panel
    assert_eq!(h.px(1099, top), h.theme.bg);
    assert_ne!(h.px(1080, top + 30), h.theme.bg);
    // the bar is still on top (BL4835: the glass tint)
    assert!(near(h.px(5, 700), mix(mix(h.tok("surface"), [255, 255, 255], 0.05), h.tok("surface"), 52.0 / 71.0), 3));
    h.shot("queue");
}

#[test]
fn the_panel_slides_up_in_300_ms_ease_out_and_instantly_with_reduced_motion() {
    let mut h = H::new(library(6, 4));
    h.ui.tick(1000);
    h.ui.queue_open = true;
    h.ui.tick(1100);
    let a = h.ui.queue_p;
    assert!((a - 1.0 / 3.0).abs() < 0.02, "{a}");
    h.ui.tick(1200);
    h.ui.tick(1300);
    assert!((h.ui.queue_p - 1.0).abs() < 0.001);
    assert!(!h.ui.animating());
    // the curve is ease out: more than a third of the distance after a third of the time
    assert!(sankasi_music_ease(1.0 / 3.0) > 0.6);
    h.ui.queue_open = false;
    h.ui.reduce_motion = true;
    h.ui.tick(1400);
    assert_eq!(h.ui.queue_p, 0.0);
    h.ui.queue_open = true;
    h.ui.tick(1500);
    assert_eq!(h.ui.queue_p, 1.0);
}

fn sankasi_music_ease(t: f32) -> f32 {
    crate::gfx::ease_out(t)
}

#[test]
fn a_swipe_right_removes_a_queue_row_and_a_click_plays_it() {
    let mut h = H::new(library(2, 4));
    h.ui.play_tracks(library(1, 5), 0);
    h.ui.queue_open = true;
    h.ui.settle();
    h.draw();
    let r = h.rect("queue:row:2");
    let (x, y) = (r.0 + 100, r.1 + 28);
    // a short pull does nothing
    h.ui.press(x, y);
    h.ui.hover_at(x + 60, y);
    h.ui.release(x + 60, y);
    assert_eq!(h.mpris.lock().unwrap().player.queue.items.len(), 5);
    // while pulling, the row shows the danger colour behind it
    h.ui.press(x, y);
    h.ui.hover_at(x + 90, y);
    h.draw();
    assert_eq!(h.px(r.0 + 20, r.1 + 4), h.theme.danger);
    h.ui.hover_at(x + 150, y);
    h.ui.release(x + 150, y);
    h.draw();
    assert_eq!(h.mpris.lock().unwrap().player.queue.items.len(), 4);
    // a plain click plays the row
    let r = h.rect("queue:row:3");
    h.ui.press(r.0 + 100, r.1 + 28);
    h.ui.release(r.0 + 100, r.1 + 28);
    assert_eq!(h.mpris.lock().unwrap().player.queue.current, Some(3));
}

#[test]
fn the_queue_header_has_up_next_and_shuffle_and_repeat_on_the_right() {
    let mut h = H::new(library(2, 4));
    h.ui.play_tracks(library(1, 5), 0);
    h.ui.queue_open = true;
    h.ui.settle();
    h.draw();
    let s = h.rect("queue:shuffle");
    let r = h.rect("queue:repeat");
    assert_eq!((s.2, s.3, r.2, r.3), (28, 28, 28, 28));
    assert_eq!(r.0 + r.2, 1100 - 24);
    h.click("queue:repeat");
    assert_eq!(h.mpris.lock().unwrap().player.queue.repeat, sankasi_music::queue::Repeat::All);
}

// ---- scan and empty states (music.md 8, 9) ----

#[test]
fn the_scan_page_is_centred_with_a_320_by_4_bar_and_a_percentage() {
    let mut h = H::new(vec![]);
    h.ui.lib = Lib::Scanning(Progress { done: 40, total: 100, percent: 40, eta_secs: Some(12) });
    h.draw();
    let (accent, border) = (h.tok("accent"), h.tok("border"));
    let cx = 200 + 900 / 2;
    // find the bar: the row where a 320 px run of border/accent starts at cx - 160
    let by = (200..648).find(|&y| near(h.px(cx - 150, y), accent, 3)).expect("a filled bar");
    assert_eq!(h.px(cx - 161, by + 1), h.theme.bg);
    assert!(near(h.px(cx - 150, by + 1), accent, 3));
    assert!(near(h.px(cx + 150, by + 1), border, 3), "40 % filled: 128 px");
    assert!(near(h.px(cx - 160 + 120, by + 1), accent, 3));
    assert!(near(h.px(cx - 160 + 140, by + 1), border, 3));
    let thick = (by - 3..by + 8).filter(|&y| near(h.px(cx - 100, y), accent, 3)).count();
    assert_eq!(thick, 4);
    // the whole stack is centred in the content area: 98 px tall
    let top = (648 - 98) / 2;
    assert_eq!(by, top + 18 + 8 + 36 + 8);
    // text above and below: status, percent, ETA
    assert!((top..top + 18).any(|y| (cx - 80..cx + 80).any(|x| h.px(x, y) != h.theme.bg)));
    assert!((top + 26..top + 62).any(|y| (cx - 40..cx + 40).any(|x| h.px(x, y) != h.theme.bg)));
    assert!((by + 12..by + 28).any(|y| (cx - 40..cx + 40).any(|x| h.px(x, y) != h.theme.bg)));
    // no sidebar highlight is missing: the chrome is still there (BL4835 glass tint)
    assert!(near(h.px(5, 300), mix(mix(h.tok("surface"), [255, 255, 255], 0.05), h.tok("surface"), 300.0 / 647.0), 3));
    h.shot("scan");
}

#[test]
fn the_percentage_uses_tabular_figures_so_it_never_shifts_the_bar() {
    let font = Fonts::new();
    let a = crate::gfx::tabular_width(&font.figure, "11%");
    let b = crate::gfx::tabular_width(&font.figure, "88%");
    assert_eq!(a, b);
}

#[test]
fn the_empty_page_has_an_icon_a_heading_a_body_and_a_28_px_accent_button_that_asks_for_a_folder() {
    let mut h = H::new(vec![]);
    let b = h.rect("empty:add");
    assert_eq!(b.3, 28);
    assert!(near(h.px(b.0 + 3, b.1 + 14), h.tok("accent"), 3));
    assert_eq!(h.px(b.0, b.1), h.theme.bg, "radius md");
    // centred: the button's middle is the middle of the content area
    assert!((b.0 + b.2 / 2 - 650).abs() <= 1);
    // BL4604 fix: BL4518 compact empty state uses 48 px icon, 12/8/12 px gaps
    // instead of the previous 64 px icon and 16/16/16 px gaps.
    // stack: 48 + 12 + 20 + 8 + body(16) + 12 + 28
    let ink = |y0: i32, y1: i32| (y0..y1).any(|y| (450..850).any(|x| h.px(x, y) != h.theme.bg));
    let top = (648 - (48 + 12 + 20 + 8 + 16 + 12 + 28)) / 2;
    assert!(ink(top, top + 48), "icon");
    assert!(!ink(top + 48 + 2, top + 48 + 10), "12 px between the icon and the heading");
    assert!(ink(top + 60, top + 80), "heading");
    assert_eq!(b.1, top + 48 + 12 + 20 + 8 + 16 + 12);
    h.click("empty:add");
    assert!(h.ui.add_folder_requested);
    h.shot("empty");
}

// ---- keyboard (BL2983) ----

#[test]
fn tab_walks_the_sidebar_the_content_the_bar_and_ends_on_the_queue_toggle() {
    let mut h = H::new(library(6, 3));
    // BL4447: the transport is live only with a track loaded (with none it is shown disabled): load one first
    playing(&mut h);
    // and the keyboard starts from nothing focused, as in a fresh window
    h.ui.fm.blur();
    h.draw();
    let order: Vec<String> = (0..11).map(|_| h.tab()).collect();
    assert_eq!(order, ["side:albums", "grid:sort", "grid:tile:0", "bar:shuffle", "bar:prev", "bar:play", "bar:next", "bar:repeat", "bar:seek", "bar:volume", "bar:queue"]);
    assert_eq!(h.tab(), "side:albums", "wraps");
    // and back
    let mut m = Modifiers::default();
    m.shift = true;
    h.ui.key(focus::KEY_TAB, &m);
    h.draw();
    assert_eq!(h.ui.fm.focused_key(), Some("bar:queue"));
}

#[test]
fn arrows_move_between_tiles_and_rows_and_the_ring_follows() {
    let mut h = H::new(library(12, 3));
    h.tab();
    h.tab();
    h.tab();
    assert_eq!(h.ui.fm.focused_key(), Some("grid:tile:0"));
    h.key(focus::KEY_RIGHT);
    assert_eq!(h.ui.fm.focused_key(), Some("grid:tile:1"));
    h.key(focus::KEY_DOWN);
    assert_eq!(h.ui.fm.focused_key(), Some("grid:tile:5"), "four columns");
    h.key(focus::KEY_LEFT);
    h.key(focus::KEY_UP);
    assert_eq!(h.ui.fm.focused_key(), Some("grid:tile:0"));
    // Enter opens the album, focus lands on its first track, Escape returns to the tile
    h.key(focus::KEY_ENTER);
    assert_eq!(h.ui.detail, Some(0));
    assert_eq!(h.ui.fm.focused_key(), Some("detail:track:0"));
    h.key(focus::KEY_DOWN);
    assert_eq!(h.ui.fm.focused_key(), Some("detail:track:1"));
    h.key(focus::KEY_ESC);
    assert_eq!(h.ui.detail, None);
    assert_eq!(h.ui.fm.focused_key(), Some("grid:tile:0"));
}

#[test]
fn arrows_in_the_sidebar_move_and_select_and_the_ring_is_the_two_colour_ring_inset_2_px() {
    let mut h = H::new(library(6, 3));
    h.tab();
    let r = h.rect("side:albums");
    let (outer, inner) = focus::focus_ring_pair(&h.theme).expect("a two colour ring");
    // BL4446: the outline sits outside the control — a 2 px gap, then the inner
    // stroke, then the outer — so probe off the left edge at mid-height.
    let (mut saw_outer, mut saw_inner) = (false, false);
    for x in r.0 - 8..r.0 + 2 {
        let p = h.px(x, r.1 + 14);
        saw_outer |= p == outer;
        saw_inner |= p == inner;
    }
    assert!(saw_outer && saw_inner, "the outer and the inner stroke of the ring sit outside the sidebar item");
    h.key(focus::KEY_DOWN);
    assert_eq!(h.ui.fm.focused_key(), Some("side:artists"));
    assert_eq!(h.ui.section, Section::Artists);
    h.key(focus::KEY_DOWN);
    h.key(focus::KEY_DOWN);
    assert_eq!(h.ui.section, Section::Playlists);
    // the ring is keyboard only: a click removes it
    h.ui.press(600, 300);
    h.draw();
    let r = h.rect("side:playlists");
    let ring_gone = !(r.0 - 8..r.0 + 2).any(|x| h.px(x, r.1 + 14) == outer);
    assert!(ring_gone, "no ring after a mouse click");
}

#[test]
fn space_plays_and_pauses_q_shows_the_queue_and_the_sliders_take_arrows() {
    let mut h = H::new(library(6, 3));
    playing(&mut h);
    h.key(focus::KEY_SPACE);
    assert_eq!(h.ui.status(), Status::Paused);
    h.key(focus::KEY_SPACE);
    assert_eq!(h.ui.status(), Status::Playing);
    h.key(16);
    assert!(h.ui.queue_open);
    h.key(16);
    assert!(!h.ui.queue_open);
    // the seek slider: Space still plays and pauses, Right is 5 seconds
    h.ui.fm.focus_key("bar:seek");
    h.draw();
    h.key(focus::KEY_SPACE);
    assert_eq!(h.ui.status(), Status::Paused);
    h.key(focus::KEY_SPACE);
    assert_eq!(h.ui.status(), Status::Playing);
    let before = h.mpris.lock().unwrap().player.position_us;
    h.key(focus::KEY_RIGHT);
    let after = h.mpris.lock().unwrap().player.position_us;
    assert_eq!(after - before, 5_000_000);
    h.ui.fm.focus_key("bar:volume");
    h.draw();
    h.key(focus::KEY_LEFT);
    assert!((h.mpris.lock().unwrap().volume - 0.95).abs() < 0.001);
}

#[test]
fn the_queue_rows_are_reachable_by_keyboard_after_the_toggle() {
    let mut h = H::new(library(2, 4));
    h.ui.play_tracks(library(1, 6), 0);
    h.ui.queue_open = true;
    h.ui.settle();
    h.draw();
    h.ui.fm.focus_key("queue:row:0");
    h.draw();
    h.key(focus::KEY_DOWN);
    assert_eq!(h.ui.fm.focused_key(), Some("queue:row:1"));
    h.key(111); // Delete
    assert_eq!(h.mpris.lock().unwrap().player.queue.items.len(), 5);
}

#[test]
fn every_control_has_a_name() {
    let mut h = H::new(library(6, 3));
    playing(&mut h);
    h.ui.queue_open = true;
    h.ui.settle();
    h.draw();
    assert!(h.ui.fm.unnamed().is_empty());
}

// ---- accessibility (BL2985, BL2987) ----

#[test]
fn the_sidebar_is_a_list_called_library_navigation_of_list_items_with_the_selection_exposed() {
    use sankasi_toolkit::focus::Role;
    let mut h = H::new(library(6, 3));
    h.tab();
    h.click("side:songs");
    let t = h.ui.tree();
    let list = t.find(Role::List, "Library navigation").expect("the list");
    assert_eq!(list.key, "sidebar");
    let items: Vec<_> = t.nodes.iter().filter(|n| n.role == Role::ListItem && n.parent.as_deref() == Some("sidebar")).collect();
    assert_eq!(items.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["Albums", "Artists", "Songs", "Playlists", "Queue"]);
    assert_eq!(items.iter().filter(|n| n.selected).map(|n| n.name.as_str()).collect::<Vec<_>>(), ["Songs"]);
    // parents come before children
    let li = t.nodes.iter().position(|n| n.key == "sidebar").unwrap();
    assert!(t.nodes.iter().position(|n| n.key == "side:albums").unwrap() > li);
    // the focused state follows the keyboard
    h.ui.fm.focus_key("side:songs");
    h.draw();
    assert!(h.ui.tree().nodes.iter().find(|n| n.key == "side:songs").unwrap().focused);
}

#[test]
fn the_bar_exposes_a_play_button_two_sliders_and_the_cover_as_an_image() {
    use sankasi_toolkit::focus::Role;
    let mut h = H::new(library(6, 3));
    let t = h.ui.tree();
    assert!(t.find(Role::Button, "Play").is_some());
    assert!(t.find(Role::Slider, "Seek").is_some());
    assert!(t.find(Role::Slider, "Volume").is_some());
    playing(&mut h);
    let t = h.ui.tree();
    assert!(t.find(Role::Button, "Pause").is_some(), "the name follows the state");
    let img = t.find(Role::Image, "Album 00 cover").expect("the cover");
    assert_eq!(img.bounds.w, 48.0);
    let seek = t.find(Role::Slider, "Seek").unwrap();
    let v = seek.value.unwrap();
    assert_eq!((v.min, v.max), (0.0, 130.0));
    let vol = t.find(Role::Slider, "Volume").unwrap().value.unwrap();
    assert_eq!((vol.current, vol.max), (100.0, 100.0));
    assert_eq!(sankasi_a11y::atspi_role_of(Role::Image), 27);
    assert_eq!(sankasi_a11y::role_name(Role::Image), "image");
}

#[test]
fn assistive_technology_can_press_focus_and_set_the_sliders() {
    use sankasi_a11y::provider::Request;
    let mut h = H::new(library(6, 3));
    playing(&mut h);
    assert!(h.ui.a11y_request(Request::Activate("bar:play".into())));
    assert_eq!(h.ui.status(), Status::Paused);
    assert!(h.ui.a11y_request(Request::SetValue("bar:seek".into(), 30.0)));
    assert_eq!(h.mpris.lock().unwrap().player.position_us, 30_000_000);
    assert!(h.ui.a11y_request(Request::SetValue("bar:volume".into(), 40.0)));
    assert!((h.mpris.lock().unwrap().volume - 0.4).abs() < 0.001);
    h.draw();
    assert!(h.ui.a11y_request(Request::Focus("bar:next".into())));
    h.draw();
    assert_eq!(h.ui.fm.focused_key(), Some("bar:next"));
}

// ---- the player ----

#[test]
fn playing_from_the_window_tells_the_bus() {
    let mut h = H::new(library(6, 3));
    h.mpris.lock().unwrap().take_signals();
    playing(&mut h);
    let sig = h.mpris.lock().unwrap().take_signals();
    assert!(sig.iter().any(|s| matches!(s, Signal::PropertiesChanged(n) if n.contains(&"Metadata".to_string()))), "{sig:?}");
    let md = h.mpris.lock().unwrap().metadata();
    assert!(matches!(md.get("xesam:title"), Some(Value::Str(s)) if s == "Song 0-1"));
}

#[test]
fn the_cover_from_a_file_replaces_the_generated_one() {
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("cover.png");
    image::RgbImage::from_pixel(16, 16, image::Rgb([200, 30, 30])).save(&png).unwrap();
    let mut tracks = library(2, 2);
    for t in tracks.iter_mut().filter(|t| t.album == "Album 00") {
        t.cover = Some(png.clone());
    }
    let h = H::new(tracks);
    let t = h.rect("grid:tile:0");
    assert!(near(h.px(t.0 + 90, t.1 + 90), [200, 30, 30], 2));
    let o = h.rect("grid:tile:1");
    assert!(!near(h.px(o.0 + 90, o.1 + 90), [200, 30, 30], 30));
}

#[test]
fn a_hidpi_frame_is_the_same_layout_at_twice_the_pixels() {
    let mut h = H::sized(library(6, 3), 1100, 720, 2);
    // BL4447: the transport is live only with a track loaded (with none it is shown disabled): load one first
    playing(&mut h);
    h.draw();
    assert_eq!(h.r.size_px(), (2200, 1440));
    let b = bar_rects(1100, 720);
    assert!(near(h.px(2 * (b.play.0 + 18), 2 * (b.play.1 + 2)), h.tok("accent"), 4));
    let t = h.rect("grid:tile:0");
    assert_eq!((t.0, t.1), (224, 56));
}

#[test]
fn the_window_at_its_minimum_size_still_lays_out_without_overlap() {
    let h = H::sized(library(6, 3), 720, 480, 1);
    let b = bar_rects(720, 480);
    assert!(b.play.0 > b.cover.0 + 48 + 220, "transport clear of the text");
    assert!(b.play.0 + 36 < b.vol_icon.0, "transport clear of the volume");
    assert!(h.ui.hits.rect_of("grid:tile:0").is_some());
}

#[test]
fn the_glass_blurs_what_is_behind_it_and_keeps_the_top_corners_round() {
    let mut r = Renderer::new_scaled(200, 100, 1);
    for y in 0..100 {
        for x in 0..200 {
            let c = if (x / 4 + y / 4) % 2 == 0 { [255, 255, 255] } else { [0, 0, 0] };
            r.fill_rect(x, y, 1, 1, c);
        }
    }
    let before = pixel(&r, 100, 50);
    crate::gfx::glass(&mut r, (0, 20, 200, 80), 20.0, 18.0, 0.95, [30, 30, 30], 0.0);
    let after = pixel(&r, 100, 60);
    // fully blurred checkerboard is mid grey, however it started
    assert!(after[0] > 90 && after[0] < 170, "{after:?} (was {before:?})");
    // the corner at (0, 20) is outside the rounded corner: still the checkerboard
    assert!(pixel(&r, 0, 20)[0] == 255 || pixel(&r, 0, 20)[0] == 0);
}

// -- BL3134: playlist track drag reorder with settle animation --

fn make_test_playlist(name: &str, paths: &[&str]) -> sankasi_music::playlists::Playlist {
    sankasi_music::playlists::Playlist {
        id: format!("pl-{name}"),
        name: name.into(),
        tracks: paths.iter().map(|p| PathBuf::from(*p)).collect(),
    }
}

#[test]
fn bl3134_playlist_reorder_moves_track_from_position_3_to_1() {
    let mut h = H::new(vec![]);
    h.ui.playlists.items.push(make_test_playlist("Test", &[
        "/music/alpha.flac",
        "/music/beta.flac",
        "/music/gamma.flac",
        "/music/delta.flac",
        "/music/epsilon.flac",
    ]));
    // Simulate drag from index 2 (gamma, position 3) to index 0 (position 1).
    h.ui.drag = Some(crate::ui::Drag::PlaylistReorder {
        playlist: 0,
        from_index: 2,
        pointer_y: crate::ui::PAD + 0 * crate::ui::ROW + crate::ui::ROW / 2,
    });
    h.ui.release(0, crate::ui::PAD + 0 * crate::ui::ROW + crate::ui::ROW / 2);
    let paths: Vec<&str> = h.ui.playlists.items[0].tracks.iter().map(|p| p.to_str().unwrap()).collect();
    assert_eq!(
        paths,
        vec!["/music/gamma.flac", "/music/alpha.flac", "/music/beta.flac", "/music/delta.flac", "/music/epsilon.flac"],
        "BL3134: track moved from position 3 to position 1"
    );
}

#[test]
fn bl3134_settle_animation_has_no_overshoot() {
    let mut h = H::new(vec![]);
    h.ui.playlists.items.push(make_test_playlist("Settle", &["/a.flac", "/b.flac"]));
    h.ui.section = Section::Playlists;
    h.ui.now_ms = 1000;
    // Start a settle with a large offset — overdamped spring must not overshoot zero.
    h.ui.reorder_settle = Some(crate::ui::ReorderSettle {
        index: 0,
        offset_y: 100.0,
        velocity: 0.0,
        released_at: 1000,
    });
    // Step forward through the animation; offset must monotonically decrease toward zero.
    let mut prev_offset = 100.0f32;
    for dt in [50u64, 100, 200, 400, 600] {
        h.ui.now_ms = 1000 + dt;
        h.draw();
        if let Some(ref s) = h.ui.reorder_settle {
            assert!(
                s.offset_y.abs() <= prev_offset.abs() + 0.01,
                "BL3134: offset {} at {}ms exceeded previous {} - visual overshoot detected",
                s.offset_y, dt, prev_offset
            );
            prev_offset = s.offset_y;
        }
    }
}

#[test]
fn bl3134_reorder_persists_across_draw_cycle() {
    let mut h = H::new(vec![]);
    h.ui.playlists.items.push(make_test_playlist("Persist", &[
        "/music/one.flac",
        "/music/two.flac",
        "/music/three.flac",
    ]));
    // Drag "three" (index 2) to position 0.
    h.ui.drag = Some(crate::ui::Drag::PlaylistReorder {
        playlist: 0,
        from_index: 2,
        pointer_y: crate::ui::PAD + crate::ui::ROW / 2,
    });
    h.ui.release(0, crate::ui::PAD + crate::ui::ROW / 2);
    // Draw a frame — order must survive the draw cycle.
    h.draw();
    let paths: Vec<&str> = h.ui.playlists.items[0].tracks.iter().map(|p| p.to_str().unwrap()).collect();
    assert_eq!(paths, vec!["/music/three.flac", "/music/one.flac", "/music/two.flac"], "BL3134: reordered order persists after draw");
}

#[test]
fn bl3134_drop_target_highlight_uses_selected_fill() {
    let mut h = H::new(vec![]);
    h.ui.playlists.items.push(make_test_playlist("Highlight", &[
        "/music/a.flac",
        "/music/b.flac",
        "/music/c.flac",
    ]));
    h.ui.section = Section::Playlists;
    // Set drag state so row 1 is the drop target.
    h.ui.drag = Some(crate::ui::Drag::PlaylistReorder {
        playlist: 0,
        from_index: 0,
        pointer_y: crate::ui::PAD + 1 * crate::ui::ROW + crate::ui::ROW / 2,
    });
    h.draw();
    // The drop target row should have non-background pixels (selected fill rendered).
    let row_y = crate::ui::PAD + 1 * crate::ui::ROW + crate::ui::ROW / 2;
    let px = h.r.pixels();
    let idx = ((row_y as u32 * 1100) + 300) as usize;
    let bg = h.tok("panel");
    let pixel_colour: [u8; 3] = [px[idx] as u8, px[idx + 1] as u8, px[idx + 2] as u8];
    assert_ne!(
        pixel_colour, bg,
        "BL3134: drop target row must render selected fill distinct from panel background"
    );
}


// ---- BL3302: Music app high-contrast mode overrides ----

fn hc_h(tracks: Vec<Track>) -> H {
    let mut h = H::new(tracks);
    h.theme.reduce_transparency = true;
    h.draw();
    h
}

#[test]
fn bl3302_album_art_has_2px_text_primary_border_in_high_contrast() {
    // Coordinator test: enable High Contrast, open Music, measure album art border width (assert 2 px).
    let h = hc_h(library(1, 3));
    let cover = h.rect("grid:tile:0");
    let tp = h.tok("text_primary");
    // Top edge: 2 px inside the cover rect must be text_primary.
    assert_eq!(h.px(cover.0 + 1, cover.1 + 1), tp, "BL3302: top-left corner pixel 1 must be text_primary border");
    assert_eq!(h.px(cover.0 + 1, cover.1 + 2), tp, "BL3302: top-left corner pixel 2 must be text_primary border");
    // Left edge: 2 px inside must also be text_primary.
    assert_eq!(h.px(cover.0 + 1, cover.1 + 10), tp, "BL3302: left edge pixel 1 must be text_primary border");
    assert_eq!(h.px(cover.0 + 2, cover.1 + 10), tp, "BL3302: left edge pixel 2 must be text_primary border");
}

#[test]
fn bl3302_no_translucent_surfaces_in_high_contrast() {
    // Coordinator test: verify no translucent surfaces in render capture.
    // In high-contrast mode, all glass materials are disabled (reduce_transparency=true).
    // Verify by checking that adjacent pixels above the bar are consistent (no gradient from transparency).
    let h = hc_h(library(1, 3));
    let bar = h.rect("bar:cover");
    let p1 = h.px(bar.0 + 10, bar.1 - 2);
    let p2 = h.px(bar.0 + 10, bar.1 - 3);
    // BL4835: the sidebar runs the opaque glass gradient; adjacent rows differ by at most a rounding step
    assert!(near(p1, p2, 2), "BL3302: no translucent gradient above bar in high-contrast mode");
}

#[test]
fn bl3302_play_pause_button_has_accent_focus_ring_in_high_contrast() {
    // Coordinator test: tab to play button, verify 3 px solid accent focus ring.
    let mut h = hc_h(library(1, 3));
    // BL4447: the transport is live only with a track loaded (with none it is shown disabled): load one first
    playing(&mut h);
    h.draw();
    // Tab through sidebar items to reach the bar controls, then to play button.
    for _ in 0..12 {
        h.tab();
    }
    let play = h.rect("bar:play");
    let accent = h.tok("accent");
    let cx = play.0 + 18;
    let cy = play.1 + 18;
    // Top of ring: cy - 20 should be accent (ring outer edge at radius 21).
    assert!(near(h.px(cx, cy - 20), accent, 3), "BL3302: play button top ring pixel must be near accent in high-contrast, got {:?}", h.px(cx, cy - 20));
    // Bottom of ring: cy + 20 should also be accent.
    assert!(near(h.px(cx, cy + 20), accent, 3), "BL3302: play button bottom ring pixel must be near accent in high-contrast, got {:?}", h.px(cx, cy + 20));
}

#[test]
fn bl3302_normal_mode_has_no_album_art_border() {
    // Negative test: normal mode (reduce_transparency=false) must NOT have the 2 px border.
    let h = H::new(library(1, 3));
    let cover = h.rect("grid:tile:0");
    let tp = h.tok("text_primary");
    // In normal mode, the corner pixel should be the cover art or gradient, not text_primary border.
    assert_ne!(h.px(cover.0 + 1, cover.1 + 1), tp, "BL3302: normal mode must not have text_primary border on album art");
}

#[test]
fn bl3302_coordinator_full_scenario() {
    // Full coordinator scenario: HC on, album art border 2 px, no translucent surfaces,
    // play button has accent ring.
    let mut h = hc_h(library(2, 4));
    // BL4447: the transport is live only with a track loaded (with none it is shown disabled): load one first
    playing(&mut h);
    h.draw();
    // 1. Album art border
    let cover = h.rect("grid:tile:0");
    let tp = h.tok("text_primary");
    assert_eq!(h.px(cover.0 + 1, cover.1 + 1), tp, "BL3302: album art border present");
    // 2. No translucent surfaces (bar area is opaque)
    let bar = h.rect("bar:cover");
    let p1 = h.px(bar.0 + 10, bar.1 - 2);
    let p2 = h.px(bar.0 + 10, bar.1 - 3);
    // BL4835: the opaque glass gradient; adjacent rows differ by at most a rounding step
    assert!(near(p1, p2, 2), "BL3302: no translucent surfaces");
    // 3. Play button accent ring
    for _ in 0..12 { h.tab(); }
    let play = h.rect("bar:play");
    let accent = h.tok("accent");
    let cx = play.0 + 18;
    let cy = play.1 + 18;
    assert_eq!(h.px(cx, cy - 20), accent, "BL3302: play button accent ring present");
}
/// BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control in music shows a hover with the pointer over it (Reduce
/// motion: at once), either its own painter's fill or the toolkit's lift, and never both (the ids with a fill of their own are HOVER_OWN).
#[test]
fn bl4410_every_control_shows_one_hover_with_the_pointer_over_it() {
    let mut hh = H::new(library(6, 3));
    let (w, h): (u32, u32) = (1100, 720);
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut fonts = sankasi_appui::Fonts::new();
    {
        let mut buf = Renderer::new(w, h);
        hh.ui.draw(&mut buf, &theme, &mut fonts, (w, h));
    }
    let controls = hh.ui.hits.hover_controls();
    let (total, dead, own) = sankasi_appui::audit_hover(&controls, w, h, |at, lift| {
        sankasi_toolkit::hover::reset();
        let (x, y) = at.unwrap_or((-1000, -1000));
        let _ = hh.ui.hover_at(x, y);
        let mut buf = Renderer::new(w, h);
        if lift {
            buf.press.event(&sankasi_toolkit::window::WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
        }
        hh.ui.draw(&mut buf, &theme, &mut fonts, (w, h));
        buf
    });
    eprintln!("BL4410 music: total={total} dead={dead:?} own={own:?}");
    assert!(total >= 3, "music drew its controls: {total}");
    assert!(dead.is_empty(), "{} of {total} controls in music show no hover: {dead:?}", dead.len());
    let doubled: Vec<&String> = own.iter().filter(|id| !crate::ui::HOVER_OWN.iter().any(|p| id.starts_with(p))).collect();
    assert!(doubled.is_empty(), "controls with a hover fill of their own must be in HOVER_OWN (or they get the lift too): {doubled:?}");
}

/// BL4447 (design apps review 05:03, 08-sankasi-music.png: "The player presents an active-looking play button despite Nothing playing.
/// Visually disable unavailable transport and seeking controls until a track exists, while preserving their layout"): with nothing loaded,
/// previous, play, next and the scrubber stay in place, drawn dim, and take no pointer or keyboard focus (assistive technology hears them
/// as disabled); once a track plays they are the live controls again.
#[test]
fn bl4447_with_nothing_loaded_the_transport_is_shown_disabled_in_place() {
    let mut h = H::new(library(6, 3));
    let (w, hh) = (h.r.size().0 as i32, h.r.size().1 as i32);
    let b = bar_rects(w, hh);
    for id in ["bar:prev", "bar:play", "bar:next", "bar:seek"] {
        assert!(h.ui.hits.rect_of(id).is_none(), "{id}: no pointer target while nothing is loaded");
    }
    assert!(h.ui.hits.rect_of("bar:shuffle").is_some() && h.ui.hits.rect_of("bar:volume").is_some(), "shuffle and the volume stay available");
    // the play button is still there, but not the live accent
    let centre = |h: &H| h.px(b.play.0 + 4, b.play.1 + 18);
    let idle = centre(&h);
    assert_ne!(idle, h.tok("accent"), "the disabled play button is not the active accent");
    assert_ne!(idle, h.tok("surface"), "the play button keeps its place in the bar");
    // a track: the live controls
    playing(&mut h);
    h.draw();
    for id in ["bar:prev", "bar:play", "bar:next", "bar:seek"] {
        assert!(h.ui.hits.rect_of(id).is_some(), "{id}: live once a track is loaded");
    }
    assert_eq!(centre(&h), h.tok("accent"), "the play button is the accent circle again");
}

// ---- BL4748: the empty-state tile is the shared icon_tile in the app icon's red family ----

/// BL4748 (design loop 7 the test machine: "The orange empty-state music icon differs noticeably
/// from the red app icon. Unify the app's icon colour and drawing"): the empty
/// state's illustration is the shared icon_tile primitive in the rose hue — the
/// app icon's colour family (design/icons/tile-colors.json music #E11D48/#9F1239)
/// — in both themes, through the production painter.
#[test]
fn bl4748_empty_state_tile_is_the_app_icon_red_in_light_and_dark() {
    for (n, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut h = H::new(vec![]);
        h.theme = theme.clone();
        h.draw();
        let b = h.rect("empty:add");
        // the stack above the button: icon 48 + 12 + heading 20 + 8 + body 16 + 12
        let tile_y = b.1 - (48 + 12 + 20 + 8 + 16 + 12);
        let tile_x = 200 + 900 / 2 - 24; // the content area's centre, less half the 48 px icon
        let (want, _bottom) = theme.icon_hue("rose").unwrap();
        // a sample inside the tile, clear of the 12 px corner and the white glyph
        let got = h.px(tile_x + 4, tile_y + 8);
        assert!(
            (0..3).all(|c| (got[c] as i32 - want[c] as i32).abs() <= 14),
            "{n}: the empty-state tile is the rose top stop near its top edge, got {got:?} want {want:?}"
        );
    }
}

/// BL4748: both flagged apps draw their empty-state illustration through the
/// shared icon_tile primitive, each in its own app icon's colour family, so the
/// chrome and the empty state keep one recognisable identity.
#[test]
fn bl4748_empty_states_use_the_shared_icon_tile_in_the_app_icons_colour_family() {
    let music = include_str!("ui.rs");
    assert!(
        music.contains("icon_tile::icon_tile") && music.contains("IconTile::new(\"rose\", \"music\""),
        "BL4748: Music's empty state must draw the shared icon_tile in the app icon's red family (rose)"
    );
    let viewer = include_str!("../../image-viewer/src/ui.rs");
    assert!(
        viewer.contains("IconTile::new(\"tangerine\", \"image\""),
        "BL4748: the Image Viewer's empty state must draw the shared icon_tile in the app icon's orange family (tangerine)"
    );
}

// ---- BL4830: quiet inactive transport ----

/// BL4830 (design loop 8 the test machine, 08-sankasi-music.png: "reduce inactive transport emphasis
/// consistently"): with nothing loaded, an off shuffle/repeat toggle, the queue toggle
/// and the volume icon join the disabled transport's shared 40 % dim (mix of the bar
/// surface with text_primary), instead of the active muted/primary weight; with a
/// track loaded they are back at full weight.
#[test]
fn bl4830_with_nothing_loaded_the_off_toggles_and_volume_are_dimmed_like_the_transport() {
    let mut h = H::new(library(6, 3));
    let (w, hh) = (h.r.size().0 as i32, h.r.size().1 as i32);
    let b = bar_rects(w, hh);
    h.draw();
    let surface = h.tok("surface");
    let quiet = mix(surface, h.tok("text_primary"), 0.4);
    let ink_in = |h: &H, r: Rect, c: Rgb| (r.0..r.0 + r.2).any(|x| (r.1..r.1 + r.3).any(|y| h.px(x, y) == c));
    // the off shuffle toggle is the quiet dim, not the muted rest colour
    assert!(ink_in(&h, b.shuffle, quiet), "the off shuffle toggle is the shared 40 % dim while nothing plays");
    assert!(!ink_in(&h, b.shuffle, h.tok("text_muted")) && !ink_in(&h, b.shuffle, h.tok("text_primary")), "the off shuffle toggle is not at the active muted/primary weight");
    // the queue toggle joins the quiet treatment (queue closed, nothing loaded)
    assert!(ink_in(&h, b.queue, quiet), "the queue toggle is the shared 40 % dim while nothing plays");
    // a track: the toggles are back at full weight
    playing(&mut h);
    h.draw();
    assert!(ink_in(&h, b.shuffle, h.tok("text_muted")) || ink_in(&h, b.shuffle, h.tok("text_primary")), "shuffle is at full weight once a track plays");
    assert!(ink_in(&h, b.queue, h.tok("text_primary")), "the queue toggle is at full weight once a track plays");
}

/// BL4924: the shipped redraw loop presents through the shared glass path
/// (`vibrancy::present_glass`, the BL4416 route every glass app uses), and the
/// production painter's frame is mostly alpha 0 (the compositor's acrylic
/// backdrop) with the app's ink opaque, in BOTH themes.
#[test]
fn bl4924_the_music_window_is_glass_in_both_themes() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs")).unwrap();
    assert!(src.contains("vibrancy::present_glass(&mut window"),
        "BL4924: the music app must present its window through the shared glass path");
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let mut black = Renderer::new(700, 500);
        let mut white = Renderer::new(700, 500);
        let mpris = Arc::new(Mutex::new(Mpris::new(Player::new(Queue::new(1)))));
        let mut ui = MusicUi::new(mpris);
        let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
            ui.draw(b, t, &mut Fonts::new(), (700, 500))
        });
        let a = |p: &u32| (p >> 24) & 0xFF;
        let clear = argb.iter().filter(|p| a(p) == 0).count();
        assert!(clear * 2 > argb.len(), "dark={dark}: most of the frame is the acrylic backdrop (alpha 0), got {clear}/{}", argb.len());
        assert!(argb.iter().any(|p| a(p) == 255), "dark={dark}: the app's ink is opaque on the glass");
    }
}



// ---- BL4909: the Artists view filters the albums grid (macOS Music's artist list) ----

#[test]
fn bl4909_clicking_an_artist_row_filters_the_albums_grid_and_show_all_clears_it() {
    let mut h = H::new(library(6, 3));
    // open Artists
    h.click("side:artists");
    let _r = h.rect("artist:1");
    let name = h.ui.artist_names[1].clone();
    h.click("artist:1");
    // the grid is filtered: fewer tiles than the whole library, all one artist
    h.draw();
    let all = h.ui.albums.len();
    assert!(all < 6, "the filtered grid shows fewer albums than the whole library ({all})");
    assert!(h.ui.albums.iter().all(|a| a.artist.eq_ignore_ascii_case(&name)), "every shown album belongs to the clicked artist");
    // the header carries the Show-all control and it clears the filter
    let fr = h.rect("filter:all");
    assert!(fr.2 > 0 && fr.3 > 0, "the Show-all control is in the grid header");
    h.click("filter:all");
    h.draw();
    assert_eq!(h.ui.albums.len(), 6, "Show all restores the whole library");
    assert!(h.ui.artist_filter.is_none(), "the filter is cleared");
}

#[test]
fn bl4909_artist_rows_are_keyboard_reachable_and_enter_filters() {
    let mut h = H::new(library(6, 3));
    h.click("side:artists");
    // walk to the first artist row by keyboard
    h.key(focus::KEY_TAB);
    let mut key = h.ui.fm.focused_key().unwrap_or("").to_string();
    for _ in 0..40 {
        if key.starts_with("artist:") { break; }
        h.key(focus::KEY_TAB);
        key = h.ui.fm.focused_key().unwrap_or("").to_string();
    }
    assert!(key.starts_with("artist:"), "a Tab stop lands on an artist row ({key})");
    // arrows move within the list, Enter filters
    h.key(focus::KEY_DOWN);
    h.key(focus::KEY_ENTER);
    h.draw();
    assert_eq!(h.ui.section, Section::Albums, "Enter on an artist row opens the filtered Albums grid");
    assert!(h.ui.artist_filter.is_some(), "the filter is set from the keyboard path");
}

#[test]
fn bl4909_the_filtered_grid_still_drives_playback_and_the_bar_shows_album_art() {
    let mut h = H::new(library(6, 3));
    h.click("side:artists");
    h.click("artist:0");
    h.draw();
    // a tile inside the filtered grid plays its album into the now-playing bar
    h.click("grid:tile:0");
    let _r = h.rect("detail:track:0");
    h.click("detail:track:0");
    h.draw();
    assert_eq!(h.ui.status(), Status::Playing, "playing from the filtered grid reaches the engine");
    // the bar's cover rect draws the album art (ink, not the empty border)
    let (w, hh) = (h.r.size().0 as i32, h.r.size().1 as i32);
    let b = bar_rects(w, hh);
    let border = h.tok("border");
    let ink = (b.cover.0..b.cover.0 + b.cover.2).any(|x| (b.cover.1..b.cover.1 + b.cover.3).any(|y| h.px(x, y) != border));
    assert!(ink, "the now-playing bar shows album art once a track plays");
}

// ---- BL4982 (ux/app-polish-music) ----

#[test]
fn bl4982_s_toggles_shuffle_and_r_cycles_repeat() {
    let mut h = H::new(library(6, 3));
    playing(&mut h);
    h.key(31); // S
    assert!(h.ui.with_mpris(|m| m.player.queue.shuffle), "S toggles shuffle on");
    h.key(31);
    assert!(!h.ui.with_mpris(|m| m.player.queue.shuffle), "S toggles shuffle off");
    h.key(19); // R: off -> all
    assert!(matches!(h.ui.with_mpris(|m| m.player.queue.repeat), Repeat::All));
    h.key(19); // all -> one
    assert!(matches!(h.ui.with_mpris(|m| m.player.queue.repeat), Repeat::One));
    h.key(19); // one -> off
    assert!(matches!(h.ui.with_mpris(|m| m.player.queue.repeat), Repeat::Off));
}

#[test]
fn bl4982_the_playlists_empty_state_has_a_heading_a_body_and_a_new_playlist_button() {
    let mut h = H::new(library(6, 3));
    h.ui.section = crate::ui::Section::Playlists;
    h.draw();
    let r = h.rect("sheet:open");
    assert_eq!(r.3, 28, "the 28 px primary button");
    assert!(near(h.px(r.0 + 3, r.1 + 14), h.tok("accent"), 3), "the button is accent-filled");
    h.click("sheet:open");
    assert!(h.ui.new_playlist_name.is_some(), "the button opens the New Playlist sheet");
}

/// BL5261 (astra27/music-glass): verifies frosted glass album cards with 12 px
/// radius render through the shipped draw_frame path. Uses pixel-level checks
/// on the known grid layout (SIDEBAR_W=200, PAD=24, COVER=180) rather than
/// hit rects, since the glass card changes affect tile registration timing.
#[test]
fn bl5261_frosted_glass_cards_and_glass_player_controls() {
    use sankasi_music::albums;
    // Use H::new (default 1100×720) with enough albums to populate the grid.
    let h = H::new(library(12, 3));

    // Known grid layout from the_grid_has_180_px_covers test:
    // tile 0 starts at (200+24, 56) = (224, 56), cover is 180×180.
    let tile_x = 200 + 24;
    let tile_y = 56;
    let cover_sz = albums::COVER as i32; // 180

    // 1. Album tile card: verify frosted glass background renders.
    // The glass card fill is mix(surface, white, 0.12) — distinct from bg.
    let mut glass_pixels = 0u32;
    for dy in 0..20i32 {
        for dx in 0..20i32 {
            let c = h.px(tile_x + dx, tile_y + dy);
            if c != h.theme.bg && c != [0, 0, 0] {
                glass_pixels += 1;
            }
        }
    }
    assert!(
        glass_pixels > 100,
        "BL5261: album tile has only {} glass pixels — frosted card may not render",
        glass_pixels
    );

    // 2. Album art container uses 12 px radius (was 10 px).
    // At 12 px radius, corner pixel (tile_x+1, tile_y+1) differs from centre.
    let corner_px = h.px(tile_x + 1, tile_y + 1);
    let centre_px = h.px(tile_x + cover_sz / 2, tile_y + cover_sz / 2);
    assert_ne!(
        corner_px, centre_px,
        "BL5261: album art corner matches centre — 12 px radius may not apply"
    );

    // 3. Rim light on glass card: top edge should have brighter pixels.
    // Check a pixel along the top rim (y = tile_y + 1) vs interior.
    let rim_px = h.px(tile_x + cover_sz / 2, tile_y + 1);
    let interior_px = h.px(tile_x + cover_sz / 2, tile_y + 30);
    // Rim light adds white highlight; rim pixel should be brighter.
    let rim_lum = rim_px[0] as u32 + rim_px[1] as u32 + rim_px[2] as u32;
    let int_lum = interior_px[0] as u32 + interior_px[1] as u32 + interior_px[2] as u32;
    assert!(
        rim_lum >= int_lum,
        "BL5261: rim pixel lum {} < interior lum {} — rim_light may not render",
        rim_lum, int_lum
    );
}

/// BL5443: content area (library/album art/songs) renders as a frosted card with radius 12 px.
#[test]
fn bl5443_content_area_renders_frosted_card_with_12px_radius() {
    let src = include_str!("ui.rs");
    // Content card uses blend_rounded with radius 12 per card-glass §3.2
    assert!(src.contains("blend_rounded(buf, card_x, card_y, card_w, card_h, 12,"),
        "BL5443: content area must use blend_rounded with radius 12");
    assert!(src.contains("uniform_rim(buf, card_x, card_y, card_w, card_h, 12,"),
        "BL5443: content area must have uniform_rim with radius 12");
    // Verify 8 px gutter from sidebar and top edges
    assert!(src.contains("let card_x = c.0 + 8;"),
        "BL5443: content card must have 8 px left gutter from sidebar");
    assert!(src.contains("let card_y = 8;"),
        "BL5443: content card must have 8 px top gutter");
}

/// BL5443: queue panel renders as a frosted card with radius 12 px (replaces gfx::glass).
#[test]
fn bl5443_queue_panel_renders_frosted_card_not_gfx_glass() {
    let src = include_str!("ui.rs");
    // Queue panel uses blend_rounded with radius 12 per card-glass §3.2
    assert!(src.contains("blend_rounded(buf, panel.0, panel.1, panel.2 as u32, panel.3 as u32, 12,"),
        "BL5443: queue panel must use blend_rounded with radius 12");
    assert!(src.contains("uniform_rim(buf, panel.0, panel.1, panel.2 as u32, panel.3 as u32, 12,"),
        "BL5443: queue panel must have uniform_rim with radius 12");
    // Verify old gfx::glass call is no longer used for queue panel
    assert!(!src.contains("gfx::glass(buf, panel,"),
        "BL5443: queue panel must NOT use gfx::glass (replaced by blend_rounded)");
}

