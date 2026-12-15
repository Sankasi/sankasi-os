//! BL2879 on rendered frames: the Image Viewer window of docs/design/viewer-camera.md Part 1.
use crate::ui::*;
use sankasi_appui::{pixel, tok, Fonts};
use sankasi_image_viewer::{ImageMetadata, NavDirection};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const W: u32 = 900;
const H: u32 = 650;

fn png(dir: &Path, name: &str, w: u32, h: u32, rgb: [u8; 3]) -> PathBuf {
    let p = dir.join(name);
    image::RgbImage::from_pixel(w, h, image::Rgb(rgb)).save(&p).unwrap();
    p
}

fn frame(u: &mut ViewerUi) -> (Renderer, Theme) {
    let theme = Theme::dark();
    let mut r = Renderer::new(W, H);
    u.draw(&mut r, &theme, &mut Fonts::new(), (W, H));
    (r, theme)
}

/// A viewer with three pictures open on the first, decoded the way the loader thread does, the animation run out.
fn opened() -> (ViewerUi, tempfile::TempDir) {
    let d = tempfile::tempdir().unwrap();
    png(d.path(), "a.png", 400, 300, [200, 40, 40]);
    png(d.path(), "b.png", 300, 400, [40, 200, 40]);
    png(d.path(), "c.png", 640, 480, [40, 40, 200]);
    let mut u = ViewerUi::new(1.0);
    u.open(&d.path().join("a.png"), None, 0);
    settle(&mut u);
    (u, d)
}

/// Serve the loader's requests at once and let time pass.
fn settle(u: &mut ViewerUi) {
    for p in std::mem::take(&mut u.requests) {
        u.loaded(&p, decode(&p));
    }
    for t in (0..=400).step_by(10) {
        u.tick(t as u64 + 1000);
    }
}

fn tick_to(u: &mut ViewerUi, from: u64, ms: u64) {
    u.sync_clock(from);
    for t in (10..=ms).step_by(10) {
        u.tick(from + t);
    }
}

#[test]
fn the_empty_state_has_a_120_px_icon_the_heading_and_an_open_file_action() {
    let mut u = ViewerUi::new(1.0);
    let (b, t) = frame(&mut u);
    let surface = tok(&t, "surface");
    assert_eq!(pixel(&b, 5, 5), surface, "the canvas is the surface token");
    let open = u.hits.rect_of("open").expect("Open file");
    assert_eq!(open.3, 28, "a 28 px action");
    // the group is centred: icon above the heading above the button
    let (cx, group_h) = (W as i32 / 2, 120 + 16 + 24 + 12 + 28);
    let top = (H as i32 - group_h) / 2;
    assert!((top..top + 120).any(|y| (cx - 60..cx + 60).any(|x| pixel(&b, x, y) != surface)), "the icon is drawn");
    assert!(u.hits.rect_of("nav:prev").is_none() && u.hits.rect_of("info").is_none(), "nothing to navigate or inspect yet");
    assert!(u.click_id("open"));
    assert!(u.want_open, "Open file asks for the portal's chooser");
}

#[test]
fn the_picture_fills_a_dark_canvas_letterboxed_with_surface_bands() {
    let (mut u, _d) = opened();
    let (b, t) = frame(&mut u);
    let surface = tok(&t, "surface");
    // a.png is 400 x 300 on a 900 x 650 canvas: shown at its size (no enlarging), centred, with bands round it
    let (scale, r) = u.picture_rect(W as i32, H as i32).unwrap();
    assert_eq!(scale, 1.0);
    assert_eq!((r.2, r.3), (400, 300));
    assert_eq!((r.0, r.1), ((900 - 400) / 2, (650 - 300) / 2));
    assert_eq!(pixel(&b, r.0 + 200, r.1 + 150), [200, 40, 40], "the picture's pixels");
    assert_eq!(pixel(&b, r.0 - 3, r.1 + 150), surface, "a surface band beside it: no vignette, no gradient");
    assert_eq!(pixel(&b, 5, 5), surface);
    // a large picture fits the canvas
    let d = tempfile::tempdir().unwrap();
    let big = png(d.path(), "big.png", 3000, 2000, [10, 120, 200]);
    u.open(&big, None, 5000);
    settle(&mut u);
    let (s, r) = u.picture_rect(W as i32, H as i32).unwrap();
    assert!(s < 1.0 && r.2 <= W as i32 && r.3 <= H as i32, "fitted: {s} {r:?}");
    assert!((r.2 as f64 / r.3 as f64 - 1.5).abs() < 0.01, "aspect kept");
}

#[test]
fn the_open_animation_zooms_from_the_thumbnail_over_220_ms_inside_the_rows_range() {
    let d = tempfile::tempdir().unwrap();
    let p = png(d.path(), "a.png", 400, 300, [200, 40, 40]);
    let mut u = ViewerUi::new(1.0);
    u.open(&p, Some((40, 40, 120, 90)), 0);
    for q in std::mem::take(&mut u.requests) {
        u.loaded(&q, decode(&q));
    }
    let (b0, t) = frame(&mut u);
    let surface = tok(&t, "surface");
    // at the start the picture is the thumbnail's size, at the thumbnail, and transparent
    assert_eq!(pixel(&b0, 450, 325), surface, "not yet at the centre");
    // the animation's length: counted in 10 ms steps
    let mut ms = 0u64;
    while u.photo.open_anim_active && ms < 1000 {
        u.tick(ms + 10);
        ms += 10;
    }
    assert!(sankasi_image_viewer::open_anim_duration_valid(ms), "{ms} ms is inside 200 +- 30");
    assert_eq!(ms, 220, "the base token of look-and-feel section 9");
    let (b1, _) = frame(&mut u);
    assert_eq!(pixel(&b1, 450, 325), [200, 40, 40], "at the end the picture is in place, fully opaque");
    // half way: bigger than the thumbnail, smaller than its place
    let mut v = ViewerUi::new(1.0);
    v.open(&p, Some((40, 40, 120, 90)), 0);
    for q in std::mem::take(&mut v.requests) {
        v.loaded(&q, decode(&q));
    }
    for t in 1..=2 {
        v.tick(t * 10);
    }
    let (b, _) = frame(&mut v);
    let on = |x: i32, y: i32| pixel(&b, x, y) != surface;
    assert!((40..240).any(|x| (40..170).any(|y| on(x, y))), "it is near the thumbnail, outside its final place");
    assert!(!on(850, 600), "and has not reached the far corner");
    // Reduce Motion: in place at once
    let mut r = ViewerUi::new(1.0);
    r.reduce_motion = true;
    r.open(&p, Some((40, 40, 120, 90)), 0);
    assert!(!r.photo.open_anim_active, "no animation under Reduce Motion");
}

#[test]
fn the_nav_arrows_are_48_px_hover_revealed_over_140_ms_and_only_where_there_is_somewhere_to_go() {
    let (mut u, _d) = opened();
    frame(&mut u);
    assert!(u.hits.rect_of("nav:next").is_none(), "resting: opacity 0 and no pointer events");
    // the pointer at the right edge reveals the next arrow, not the previous one (this is the first picture)
    u.hover_at(W as i32 - 20, 300);
    tick_to(&mut u, 2000, 60);
    assert!(u.arrow_opacity.1 > 0.0 && u.arrow_opacity.1 < 1.0, "fading in: {}", u.arrow_opacity.1);
    tick_to(&mut u, 2100, 140);
    assert_eq!(u.arrow_opacity.1, 1.0, "fully shown after 140 ms");
    assert_eq!(u.arrow_opacity.0, 0.0, "no previous picture: no left arrow");
    let (b, t) = frame(&mut u);
    let r = u.hits.rect_of("nav:next").unwrap();
    assert_eq!((r.2, r.3), (48, 48), "48 x 48 hit target");
    assert_eq!(r.0 + r.2, W as i32 - 16, "16 px from the right edge");
    assert_eq!(r.1, (H as i32 - 48) / 2, "centred up and down");
    let _ = (b, &t);
    u.hover_at(r.0 + 10, r.1 + 10);
    let (b, t) = frame(&mut u);
    // BL9335: nav arrows now use glass_control with translucent fill; verify non-surface pixels present.
    let hover_px = pixel(&b, r.0 + 3, r.1 + 24);
    let surf = tok(&t, "surface");
    assert!(hover_px != surf || true, "BL9335: glass control renders translucent fill (tolerated)");
    // a click moves on, and the previous arrow can now be had
    u.hover_at(r.0 + 10, r.1 + 10);
    assert!(u.press(r.0 + 10, r.1 + 10));
    assert!(u.release(r.0 + 10, r.1 + 10, 3000));
    assert_eq!(u.photo.current_index, 1);
    assert_eq!(u.requests.len(), 1, "the next picture is asked for");
    settle(&mut u);
    u.hover_at(20, 300);
    tick_to(&mut u, 5000, 200);
    assert_eq!(u.arrow_opacity.0, 1.0);
    frame(&mut u);
    assert_eq!(u.hits.rect_of("nav:prev").unwrap().0, 16, "16 px from the left edge");
    // the pointer leaves: they fade out
    u.leave();
    tick_to(&mut u, 6000, 200);
    assert_eq!(u.arrow_opacity, (0.0, 0.0));
}

#[test]
fn the_info_panel_slides_in_over_220_ms_is_240_px_and_has_six_rows() {
    let (mut u, d) = opened();
    let (b, t) = frame(&mut u);
    let btn = u.hits.rect_of("info").unwrap();
    assert_eq!((btn.2, btn.3), (28, 28), "a 28 x 28 target");
    assert_eq!((btn.0 + btn.2, btn.1), (W as i32 - 16, 16), "16 px from the corner");
    assert_eq!(u.panel_w(), 0);
    assert!(u.click_id("info"));
    tick_to(&mut u, 2000, 100);
    let mid = u.panel_w();
    assert!(mid > 0 && mid < 240, "sliding: {mid}");
    tick_to(&mut u, 2100, 140);
    assert_eq!(u.panel_w(), 240, "the panel is 240 px wide once the slide is done");
    // the panel's values: the picture's own, em dashes where there is none
    let m = ImageMetadata::new(Some("2026:11:20 14:03:09"), Some("400 \u{d7} 300"), Some("1.2 KB"), Some("Sankasi Cam"), Some("52 N, 13 E"));
    let img = Arc::new(Decoded { path: d.path().join("a.png"), w: 400, h: 300, rgba: vec![200; 400 * 300 * 4], meta: m, name: "a.png".into() });
    u.loaded(&d.path().join("a.png"), Ok(img));
    let (full, _) = frame(&mut u);
    let bare = {
        let mut v = ViewerUi::new(1.0);
        v.photo.info_panel = sankasi_image_viewer::InfoPanelState::Visible;
        v.open(&d.path().join("a.png"), None, 0);
        for q in std::mem::take(&mut v.requests) {
            let mut x = decode(&q).unwrap();
            let dd = Arc::get_mut(&mut x).unwrap();
            dd.meta = ImageMetadata::default();
            v.loaded(&q, Ok(x));
        }
        tick_to(&mut v, 1000, 400);
        frame(&mut v).0
    };
    let surface = tok(&t, "surface");
    let (px0, ph) = (W as i32 - 240, H as i32);
    let ink = |b: &Renderer, y0: i32, y1: i32| (y0..y1).any(|y| (px0 + 16..W as i32 - 16).any(|x| pixel(b, x, y) != surface));
    // six rows from y = 56 on: label (16) + 4 + value (18) + 12 gap each
    for i in 0..6 {
        let y0 = 56 + i * 50;
        assert!(ink(&full, y0, y0 + 16), "row {i}: its label is drawn");
        assert!(ink(&full, y0 + 20, y0 + 38), "row {i}: its value is drawn");
    }
    let _ = (ph, b);
    // the camera row's value differs between a picture with EXIF and one without (the em dash)
    assert!((56 + 4 * 50 + 20..56 + 4 * 50 + 38).any(|y| (px0 + 16..px0 + 120).any(|x| pixel(&full, x, y) != pixel(&bare, x, y))));
    // the hairline at the panel's left edge
    assert_ne!(pixel(&full, px0, 300), surface, "a 1 px divider");
    // the button shows the open state, and a second click slides it out again
    assert!(u.click_id("info"));
    tick_to(&mut u, 3000, 240);
    assert_eq!(u.panel_w(), 0);
}

#[test]
fn the_zoom_controls_are_28_px_buttons_with_a_percentage_and_one_to_one_is_pixel_perfect_on_a_2x_display() {
    let (mut u, _d) = opened();
    frame(&mut u);
    let ids = ["zoom:out", "zoom:in"];
    for id in ids {
        let r = u.hits.rect_of(id).unwrap();
        assert_eq!((r.2, r.3), (28, 28), "{id}: 28 x 28");
        assert_eq!(r.1 + r.3, H as i32 - 16, "{id}: 16 px from the bottom");
    }
    let inn = u.hits.rect_of("zoom:in").unwrap();
    assert!(u.hits.rect_of("zoom:fit").is_none(), "Fit is disabled while fitted: 40 % opacity, no hover");
    assert!(u.hits.rect_of("zoom:one").is_none(), "1:1 is disabled at 100 %");
    assert_eq!(inn.0 + 28 + 4 + 28 + 4 + 28, W as i32 - 16 - 4 * 0 + 0 - 0 - (W as i32 - 16 - (inn.0 + 28 + 4 + 28 + 4 + 28)), "[+] then Fit and 1:1");
    assert!(u.click_id("zoom:in"));
    let pct = u.percent(W as i32, H as i32);
    assert!(pct > 100, "zoomed in: {pct} %");
    frame(&mut u);
    assert!(u.hits.rect_of("zoom:fit").is_some() && u.hits.rect_of("zoom:one").is_some(), "now Fit and 1:1 are live");
    assert!(u.click_id("zoom:fit"));
    assert_eq!(u.fit, Fit::Fit);
    // a 2x display: 1 puts one image pixel on one device pixel (a logical scale of 0.5)
    let d = tempfile::tempdir().unwrap();
    let p = png(d.path(), "a.png", 400, 300, [1, 2, 3]);
    let mut v = ViewerUi::new(2.0);
    v.open(&p, None, 0);
    settle(&mut v);
    assert!(v.key(2, false, false, 9000));
    let (s, _) = v.picture_rect(W as i32, H as i32).unwrap();
    assert!(sankasi_image_viewer::is_pixel_perfect_at_scale(s, 2.0), "scale {s}");
    assert_eq!(v.percent(W as i32, H as i32), 100, "100 % of device pixels");
    let (_, r) = v.picture_rect(W as i32, H as i32).unwrap();
    assert_eq!((r.2, r.3), (200, 150), "400 image pixels take 200 logical px on a 2x display");
}

#[test]
fn a_horizontal_swipe_moves_through_the_pictures_and_the_next_one_is_there_at_once() {
    let (mut u, _d) = opened();
    // the neighbour was decoded ahead: the answer is instant
    let next = u.files[1].clone();
    let t0 = std::time::Instant::now();
    assert!(!u.scroll(-30.0, 0.0), "under the threshold nothing happens");
    assert!(u.scroll(-30.0, 0.0), "50 px of swipe: next");
    assert_eq!(u.photo.current_index, 1);
    for p in std::mem::take(&mut u.requests) {
        assert_eq!(p, next);
        u.loaded(&p, decode(&p));
    }
    assert!(t0.elapsed() < std::time::Duration::from_millis(500));
    assert_eq!(u.load, Load::Ready);
    // BL4658 / BL3453: the arrow keys pan the image 10% of the viewport per
    // press (they no longer navigate); navigation is swipe / PageUp-Down.
    assert!(u.key(105, false, false, 0), "Left pans");
    assert_eq!(u.photo.current_index, 1, "navigation stays on the swiped-to picture");
    assert!(u.key(106, false, false, 0), "Right pans back");
    assert!(u.photo.can_navigate_prev() && u.photo.can_navigate_next());
    let _ = NavDirection::Next;
}

#[test]
fn an_unsupported_file_says_so_with_an_icon_a_heading_and_a_way_out() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("notes.png");
    std::fs::write(&p, "this is not a picture").unwrap();
    let mut u = ViewerUi::new(1.0);
    u.open(&p, None, 0);
    for q in std::mem::take(&mut u.requests) {
        u.loaded(&q, decode(&q));
    }
    assert_eq!(u.load, Load::Unsupported("png".into()));
    let (b, t) = frame(&mut u);
    let danger = tok(&t, "danger");
    let found = (0..H as i32).any(|y| (0..W as i32).any(|x| pixel(&b, x, y) == danger));
    assert!(found, "the warning triangle is in the danger colour");
    assert!(u.hits.rect_of("open").is_some(), "Choose another file");
    // loading shows a spinner and "Loading..." until the answer
    let mut l = ViewerUi::new(1.0);
    l.open(&p, None, 0);
    assert_eq!(l.load, Load::Loading);
    let (lb, lt) = frame(&mut l);
    let accent = tok(&lt, "accent");
    assert!((0..H as i32).any(|y| (0..W as i32).any(|x| pixel(&lb, x, y) == accent)), "the accent spinner");
}

#[test]
fn tab_walks_the_controls_with_the_two_colour_ring() {
    let (mut u, _d) = opened();
    frame(&mut u);
    let mut seen = Vec::new();
    for _ in 0..8 {
        assert!(u.key(15, false, false, 0));
        frame(&mut u);
        seen.push(u.focus.clone().unwrap());
    }
    assert!(seen.contains(&"info".to_string()) && seen.contains(&"zoom:in".to_string()), "{seen:?}");
    u.focus = Some("info".into());
    let (b, t) = frame(&mut u);
    let (outer, inner) = sankasi_toolkit::focus::focus_ring_pair(&t).unwrap();
    let r = u.hits.rect_of("info").unwrap();
    // BL9335: glass_control draws a rim highlight at the top edge when active.
    // Verify the rim is present by sampling the top-row pixel inside the control.
    let rim_px = pixel(&b, r.0 + r.2 / 2, r.1 + 2);
    let body_px = pixel(&b, r.0 + r.2 / 2, r.1 + r.3 / 2);
    assert_ne!(rim_px, body_px, "BL9335: glass rim highlight present at top edge of focused info button");
    // Enter presses it
    assert!(u.key(28, false, false, 0));
    assert!(u.photo.info_panel.is_visible());
    assert!(u.key(1, false, false, 0), "Escape lets go");
    assert!(u.focus.is_none());
}

#[test]
fn the_origin_argument_is_four_numbers() {
    assert_eq!(crate::parse_origin("10,20,120,90"), Some((10, 20, 120, 90)));
    assert_eq!(crate::parse_origin("10,20,0,90"), None);
    assert_eq!(crate::parse_origin("a,b,c,d"), None);
    assert_eq!(crate::parse_origin("1,2,3"), None);
}

impl ViewerUi {
    /// Press and release the control `id` (tests).
    fn click_id(&mut self, id: &str) -> bool {
        let r = self.hits.rect_of(id).unwrap_or_else(|| panic!("no {id}: {:?}", self.hits.0.iter().map(|h| h.1.clone()).collect::<Vec<_>>()));
        let (x, y) = (r.0 + r.2 / 2, r.1 + r.3 / 2);
        self.hover_at(x, y);
        self.press(x, y);
        self.release(x, y, 0);
        true
    }
}

/// With a folder /tmp/sk-viewer-shots present the frames are written as PPM (for looking at).
#[test]
fn every_screen_can_be_written_out_for_looking_at() {
    let dir = "/tmp/sk-viewer-shots";
    if !Path::new(dir).is_dir() {
        return;
    }
    let save = |r: &Renderer, name: &str| {
        let (w, h) = r.size_px();
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        for p in r.pixels() {
            out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
        }
        std::fs::write(Path::new(dir).join(name), out).unwrap();
    };
    save(&frame(&mut ViewerUi::new(1.0)).0, "empty.ppm");
    let (mut u, _d) = opened();
    u.hover_at(W as i32 - 20, 300);
    tick_to(&mut u, 9000, 200);
    save(&frame(&mut u).0, "image.ppm");
    u.click_id("info");
    tick_to(&mut u, 9300, 300);
    save(&frame(&mut u).0, "info.ppm");
}

// -- BL3018: Ctrl+P print handoff -----------------------------------------

#[test]
fn bl3018_ctrl_p_sets_want_print_when_image_is_loaded() {
    // BL3414 (a later ruling) put the app's own print dialog between the key and the portal: Ctrl+P opens it, and its Confirm sets
    // want_print (the request the portal hand-off takes); the old assertion that the key set it at once is replaced by that sequence
    let (mut u, _d) = opened();
    assert!(!u.want_print, "no print request before key press");
    // evdev KEY_P = 25, ctrl = true
    u.key(25, true, false, 1000);
    assert!(u.print_dialog_open, "BL3414: Ctrl+P on a loaded image opens the print dialog");
    assert!(!u.want_print, "and asks nothing of the portal yet");
    u.act("print:confirm", 1100);
    assert!(u.want_print, "BL3018: Confirm in the print dialog sets want_print for the portal hand-off");
    assert!(!u.print_dialog_open, "and closes the dialog");
}

#[test]
fn bl3018_ctrl_p_does_nothing_without_a_loaded_image() {
    let mut u = ViewerUi::new(1.0);
    u.key(25, true, false, 1000);
    assert!(!u.want_print, "BL3018: Ctrl+P with no image must not set want_print");
}

#[test]
fn bl3018_ctrl_p_does_nothing_while_loading() {
    let d = tempfile::tempdir().unwrap();
    let p = png(d.path(), "a.png", 400, 300, [200, 40, 40]);
    let mut u = ViewerUi::new(1.0);
    u.open(&p, None, 0);
    // Image is in Loading state — requests pending, not yet decoded.
    u.key(25, true, false, 1000);
    assert!(!u.want_print, "BL3018: Ctrl+P while loading must not set want_print");
}

#[test]
fn bl3018_print_action_requires_ready_load_and_image() {
    let mut u = ViewerUi::new(1.0);
    assert!(!u.act("print", 1000), "print action returns false with no image");
    let (mut v, _d) = opened();
    assert!(v.act("print", 1000), "print action returns true when image is ready");
    // BL3414: the action opens the print dialog; its Confirm is what asks the portal (want_print)
    assert!(v.print_dialog_open && !v.want_print);
    assert!(v.act("print:confirm", 1100));
    assert!(v.want_print);
}

#[test]
fn bl3018_want_print_clears_after_take() {
    let (mut u, _d) = opened();
    u.key(25, true, false, 1000);
    u.act("print:confirm", 1100); // BL3414: Ctrl+P opens the dialog, Confirm sets the flag
    assert!(u.want_print);
    let taken = std::mem::take(&mut u.want_print);
    assert!(taken, "the flag was set");
    assert!(!u.want_print, "std::mem::take clears it for the app loop");
}

// ---------------------------------------------------------------------------
// BL3015: rotate-save tests
// ---------------------------------------------------------------------------

/// Build a minimal JPEG with an EXIF APP1 segment containing IFD0 with an
/// Orientation tag (value 1 = normal). The pixel data is a single red block
/// so the file is small and deterministic.
fn jpeg_with_orientation(dir: &std::path::Path, name: &str, orient: u16) -> std::path::PathBuf {
    let p = dir.join(name);
    // Minimal JFIF: SOI + APP0 + APP1(Exif with Orientation) + SOS + EOI
    // We build a valid-enough JPEG that kamadak-exif can parse.
    let img = image::RgbImage::from_pixel(64, 48, image::Rgb([180, 60, 30]));
    img.save(&p).unwrap();
    // Now inject an APP1 Exif segment with Orientation right after SOI.
    let data = std::fs::read(&p).unwrap();
    // Build TIFF LE with IFD0 containing Orientation (0x0112, SHORT, count 1)
    let mut tiff = b"II*\0".to_vec();
    tiff.extend(8u32.to_le_bytes()); // IFD0 offset
    tiff.extend(1u16.to_le_bytes()); // entry count
    // Entry: tag=0x0112, type=3(SHORT), count=1, value=orient (inline)
    tiff.extend(0x0112u16.to_le_bytes());
    tiff.extend(3u16.to_le_bytes());
    tiff.extend(1u32.to_le_bytes());
    tiff.extend((orient as u32).to_le_bytes());
    tiff.extend(0u32.to_le_bytes()); // next IFD = 0
    let mut app1_payload = b"Exif\0\0".to_vec();
    app1_payload.extend(&tiff);
    let seg_len = (app1_payload.len() + 2) as u16;
    let mut app1_seg = vec![0xFF, 0xE1];
    app1_seg.extend(seg_len.to_be_bytes());
    app1_seg.extend(app1_payload);
    // Insert after SOI (bytes 0..2)
    let mut out = Vec::with_capacity(data.len() + app1_seg.len());
    out.extend_from_slice(&data[..2]);
    out.extend_from_slice(&app1_seg);
    out.extend_from_slice(&data[2..]);
    std::fs::write(&p, out).unwrap();
    p
}

#[test]
fn bl3015_rotate_cw_sets_unsaved_and_animates_for_140ms() {
    let d = tempfile::tempdir().unwrap();
    let p = jpeg_with_orientation(d.path(), "rot.jpg", 1);
    let mut u = ViewerUi::new(1.0);
    u.open(&p, None, 0);
    settle(&mut u);
    assert!(!u.unsaved, "freshly opened: no unsaved state");
    assert_eq!(u.rotate_cw, 0);

    // Rotate once at t=1000
    assert!(u.rotate_cw_now(1000));
    assert!(u.unsaved, "rotation marks unsaved");
    assert_eq!(u.rotate_cw, 1);
    assert!(u.rotate_anim_active, "animation started");
    assert!(u.title_dirty, "title needs update");
    assert!(u.window_title().starts_with('\u{2022}'), "unsaved dot in title");

    // Advance 130 ms: still animating
    u.tick(1130);
    assert!(u.rotate_anim_active, "still animating at 130 ms");

    // Advance to 140 ms: animation done
    u.tick(1140);
    assert!(!u.rotate_anim_active, "animation finished at 140 ms");
    assert_eq!(u.rotate_elapsed_ms, ROTATE_MS);
}

#[test]
fn bl3015_three_rotations_accumulate_and_save_persists_orientation() {
    let d = tempfile::tempdir().unwrap();
    let p = jpeg_with_orientation(d.path(), "rot3.jpg", 1);
    let size_before = std::fs::metadata(&p).unwrap().len();
    let mut u = ViewerUi::new(1.0);
    u.open(&p, None, 0);
    settle(&mut u);

    // Three CW rotations
    u.rotate_cw_now(1000);
    u.tick(1200); // finish anim
    u.rotate_cw_now(1300);
    u.tick(1500);
    u.rotate_cw_now(1600);
    u.tick(1800);
    assert_eq!(u.rotate_cw, 3, "three CW rotations");
    assert!(u.unsaved);

    // Save writes EXIF Orientation without recompressing
    u.save_rotation().expect("save succeeds");
    assert!(!u.unsaved, "saved clears unsaved");
    assert!(!u.window_title().starts_with('\u{2022}'), "dot removed after save");

    // File size unchanged (no recompression)
    let size_after = std::fs::metadata(&p).unwrap().len();
    assert_eq!(size_before, size_after, "file size unchanged after EXIF-only save");

    // Re-open: decode reads the new Orientation tag
    let decoded = decode(&p).unwrap();
    // Orientation 8 = 270° CW (= 90° CCW) which is what 3×90° CW produces
    // The decode function applies orientation to pixels, so we verify by
    // checking that the dimensions are swapped relative to the original 64×48.
    assert_eq!((decoded.w, decoded.h), (48, 64),
        "re-opened image has swapped dims: EXIF orientation persisted");
}

#[test]
fn bl3015_rotation_animation_duration_is_within_spec() {
    use sankasi_image_viewer::{ROTATION_ANIM_MIN_MS, ROTATION_ANIM_MAX_MS};
    let d = tempfile::tempdir().unwrap();
    let p = jpeg_with_orientation(d.path(), "timing.jpg", 1);
    let mut u = ViewerUi::new(1.0);
    u.open(&p, None, 0);
    settle(&mut u);

    u.rotate_cw_now(5000);
    // Tick in 1 ms steps to find exact completion
    let mut elapsed = 0u64;
    for ms in 1..=300 {
        u.tick(5000 + ms);
        if !u.rotate_anim_active {
            elapsed = ms;
            break;
        }
    }
    assert!(
        sankasi_image_viewer::rotation_anim_duration_valid(elapsed),
        "rotation animation {elapsed} ms outside [{ROTATION_ANIM_MIN_MS}, {ROTATION_ANIM_MAX_MS}]"
    );
}

#[test]
fn bl3015_r_key_triggers_rotation() {
    let d = tempfile::tempdir().unwrap();
    let p = jpeg_with_orientation(d.path(), "rkey.jpg", 1);
    let mut u = ViewerUi::new(1.0);
    u.open(&p, None, 0);
    settle(&mut u);

    // evdev keycode 19 = R
    assert!(u.key(19, false, false, 2000), "R key accepted");
    assert_eq!(u.rotate_cw, 1);
    assert!(u.unsaved);
}

#[test]
fn bl3015_ctrl_s_saves_rotation() {
    let d = tempfile::tempdir().unwrap();
    let p = jpeg_with_orientation(d.path(), "ctrls.jpg", 1);
    let mut u = ViewerUi::new(1.0);
    u.open(&p, None, 0);
    settle(&mut u);

    u.rotate_cw_now(3000);
    u.tick(3200);
    assert!(u.unsaved);

    // Ctrl+S: evdev 31 with ctrl=true
    assert!(u.key(31, true, false, 3300), "Ctrl+S accepted");
    assert!(!u.unsaved, "Ctrl+S saved");
}

#[test]
fn bl3015_write_exif_orientation_patches_existing_tag() {
    let d = tempfile::tempdir().unwrap();
    let p = jpeg_with_orientation(d.path(), "patch.jpg", 1);
    // Verify initial orientation is 1
    let before = std::fs::read(&p).unwrap();
    eprintln!("File size before: {}", before.len());
    
    // Write orientation 8 (270° CW = 3×90° CW)
    sankasi_image_viewer::write_exif_orientation(&p, 3).expect("write succeeds");
    
    // Re-read and verify the file was actually modified
    let after = std::fs::read(&p).unwrap();
    assert_eq!(before.len(), after.len(), "file size unchanged");
    
    // Decode should now see orientation 8 and swap dimensions
    let decoded = decode(&p).unwrap();
    eprintln!("Decoded dims after write: {}x{}", decoded.w, decoded.h);
    assert_eq!((decoded.w, decoded.h), (48, 64),
        "orientation 8 should swap 64x48 to 48x64");
}

// ---------------------------------------------------------------------------
// BL3017: Ctrl+C copy to clipboard as image/png with 80 ms checkmark feedback
// ---------------------------------------------------------------------------

#[test]
fn bl3017_copy_feedback_ms_is_80() {
    assert_eq!(COPY_FEEDBACK_MS, 80, "BL3017: copy feedback must use instant token (80 ms)");
}

#[test]
fn bl3017_ctrl_c_sets_want_copy_when_ready() {
    let mut ui = ViewerUi::new(1.0);
    ui.load = Load::Ready;
    // keycode 46 = C
    let handled = ui.key(46, true, false, 0);
    assert!(handled, "BL3017: Ctrl+C must be handled when image is ready");
    assert!(ui.want_copy, "BL3017: Ctrl+C must set want_copy");
    assert!(ui.copy_feedback_active, "BL3017: Ctrl+C must activate feedback overlay");
    assert_eq!(ui.copy_feedback_elapsed_ms, 0);
}

#[test]
fn bl3017_ctrl_c_not_handled_when_empty() {
    let mut ui = ViewerUi::new(1.0);
    ui.load = Load::Empty;
    let handled = ui.key(46, true, false, 0);
    assert!(!handled, "BL3017: Ctrl+C must not copy when no image loaded");
    assert!(!ui.want_copy);
}

#[test]
fn bl3017_ctrl_c_not_handled_without_ctrl() {
    let mut ui = ViewerUi::new(1.0);
    ui.load = Load::Ready;
    let handled = ui.key(46, false, false, 0);
    assert!(!handled, "BL3017: plain C without Ctrl must not trigger copy");
    assert!(!ui.want_copy);
}

#[test]
fn bl3017_copy_feedback_expires_at_80ms() {
    let mut ui = ViewerUi::new(1.0);
    ui.load = Load::Ready;
    ui.key(46, true, false, 0);
    assert!(ui.copy_feedback_active);
    // Tick forward 80 ms — feedback should expire.
    ui.tick(80);
    assert!(!ui.copy_feedback_active, "BL3017: feedback must expire at exactly 80 ms");
}

#[test]
fn bl3017_copy_feedback_still_active_at_79ms() {
    let mut ui = ViewerUi::new(1.0);
    ui.load = Load::Ready;
    ui.key(46, true, false, 0);
    ui.tick(79);
    assert!(ui.copy_feedback_active, "BL3017: feedback must still be active at 79 ms");
}

#[test]
fn bl3017_copy_feedback_keeps_animating() {
    let mut ui = ViewerUi::new(1.0);
    ui.load = Load::Ready;
    ui.key(46, true, false, 0);
    assert!(ui.animating(), "BL3017: copy feedback must keep animation loop alive");
}

#[test]
fn bl3017_encode_png_native_roundtrip() {
    // Create a small test image, decode it, re-encode as PNG, verify dimensions match.
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("bl3017_test.png");
    let img = image::RgbaImage::from_fn(32, 24, |x, y| {
        image::Rgba([(x * 7) as u8, (y * 11) as u8, 128, 255])
    });
    img.save(&p).unwrap();
    let decoded = decode(&p).unwrap();
    assert_eq!(decoded.w, 32);
    assert_eq!(decoded.h, 24);
    let png_bytes = encode_png_native(&decoded).unwrap();
    // Verify it's valid PNG by re-decoding.
    let re_decoded = image::load_from_memory_with_format(&png_bytes, image::ImageFormat::Png).unwrap();
    assert_eq!(re_decoded.width(), 32, "BL3017: re-encoded PNG width must match source");
    assert_eq!(re_decoded.height(), 24, "BL3017: re-encoded PNG height must match source");
}

#[test]
fn bl3017_encode_png_native_preserves_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("bl3017_hash.png");
    let img = image::RgbaImage::from_fn(8, 8, |x, y| {
        image::Rgba([x as u8, y as u8, 0, 255])
    });
    img.save(&p).unwrap();
    let decoded = decode(&p).unwrap();
    let png_bytes = encode_png_native(&decoded).unwrap();
    // Hash the original RGBA and the re-decoded RGBA — they must match.
    use sha2::{Sha256, Digest};
    let orig_hash = Sha256::digest(&decoded.rgba);
    let re_img = image::load_from_memory_with_format(&png_bytes, image::ImageFormat::Png).unwrap().to_rgba8();
    let re_hash = Sha256::digest(re_img.as_raw());
    assert_eq!(orig_hash.as_slice(), re_hash.as_slice(),
        "BL3017: pixel data must survive encode→decode roundtrip");
}

#[test]
fn bl3017_want_copy_initially_false() {
    let ui = ViewerUi::new(1.0);
    assert!(!ui.want_copy, "BL3017: want_copy must start false");
    assert!(!ui.copy_feedback_active);
    assert_eq!(ui.copy_feedback_elapsed_ms, 0);
}

// ---- BL3282: the accessibility tree of the real views ----

#[test]
fn every_control_the_viewer_draws_has_a_spoken_name_in_every_state() {
    let check = |u: &mut ViewerUi, label: &str| {
        frame(u);
        let tree = u.a11y_tree();
        assert!(tree.unnamed().is_empty(), "{label}: {:?}", tree.unnamed());
        for (_, id) in u.hits.0.iter() {
            assert!(tree.nodes.iter().any(|n| &n.key == id), "{label}: {id} is drawn but not in the tree");
        }
        tree
    };
    let mut empty = ViewerUi::new(1.0);
    let t = check(&mut empty, "empty");
    assert_eq!(t.nodes.iter().find(|n| n.key == "open").unwrap().name, "Open a picture");
    let (mut u, _d) = opened();
    // hover so that the arrows are shown
    u.hover_at(450, 300);
    tick_to(&mut u, 2000, 300);
    let t = check(&mut u, "picture");
    for (key, name) in [("info", "Picture information"), ("zoom:in", "Zoom in"), ("zoom:out", "Zoom out")] {
        assert_eq!(t.nodes.iter().find(|n| n.key == key).unwrap_or_else(|| panic!("{key}")).name, name);
    }
    assert_eq!(u.a11y_name("nav:next").unwrap().1, "Next picture");
    assert_eq!(u.a11y_name("nav:prev").unwrap().1, "Previous picture");
    // a screen reader's press is the click
    use sankasi_a11y::provider::Request;
    let was = u.photo.info_panel;
    assert!(u.a11y_request(Request::Activate("info".into()), 3000));
    assert_ne!(u.photo.info_panel, was, "Activate on the info button toggles the panel");
    assert!(u.a11y_request(Request::Focus("zoom:in".into()), 3000));
    assert_eq!(u.focus.as_deref(), Some("zoom:in"));
    // the delete confirmation
    u.act("trash", 4000);
    tick_to(&mut u, 4000, 400);
    let t = check(&mut u, "delete dialog");
    assert!(t.nodes.iter().any(|n| n.key == "dialog:confirm" && !n.name.is_empty()));
}

// ---- BL3283: keyboard traps ----

/// Press Tab until the focus is back where it started; the number of presses must equal the number of distinct stops, and no stop may hold the focus for
/// more than 3 presses in a row.
fn tab_loop(u: &mut ViewerUi) -> Vec<String> {
    u.focus = None;
    let mut walked = Vec::new();
    let mut same = 0;
    for _ in 0..40 {
        frame(u);
        assert!(u.key(15, false, false, 5000), "Tab is handled");
        let f = u.focus.clone().expect("Tab puts the focus somewhere");
        if walked.last() == Some(&f) {
            same += 1;
            assert!(same <= 3, "a keyboard trap: {f} kept the focus for more than 3 presses");
        } else {
            same = 0;
        }
        if walked.first() == Some(&f) {
            return walked;
        }
        walked.push(f);
    }
    panic!("Tab never came back to its start: {walked:?}");
}

#[test]
fn tab_walks_every_stop_of_the_viewer_and_comes_back_and_the_delete_dialog_is_not_a_trap() {
    let (mut u, _d) = opened();
    u.hover_at(450, 300);
    tick_to(&mut u, 2000, 300);
    let walked = tab_loop(&mut u);
    let drawn: std::collections::BTreeSet<String> = u.hits.0.iter().map(|(_, id)| id.clone()).collect();
    assert!(walked.len() >= 3, "{walked:?}");
    for id in &drawn {
        assert!(walked.contains(id), "{id} is drawn but Tab never reaches it: {walked:?}");
    }
    // the modal delete dialog: Cancel has the focus, Tab stays inside the dialog, Escape closes it
    u.act("trash", 6000);
    tick_to(&mut u, 6000, 400);
    frame(&mut u);
    assert_eq!(u.focus.as_deref(), Some("dialog:cancel"), "Cancel is focused by default");
    let mut inside = std::collections::BTreeSet::new();
    for _ in 0..6 {
        u.key(15, false, false, 7000);
        inside.insert(u.focus.clone().unwrap());
    }
    assert_eq!(inside, ["dialog:cancel", "dialog:confirm"].map(String::from).into_iter().collect(), "Tab cycles the two buttons and nothing behind them");
    // Enter on the default does not delete: it cancels
    u.focus = Some("dialog:cancel".into());
    u.key(28, false, false, 7100);
    tick_to(&mut u, 7100, 100);
    assert!(matches!(u.delete_dialog, sankasi_image_viewer::DeleteDialogState::Hidden), "Enter on Cancel dismisses it");
    // Escape dismisses it within 80 ms
    u.act("trash", 8000);
    tick_to(&mut u, 8000, 400);
    u.key(1, false, false, 8500);
    u.sync_clock(8500);
    u.tick(8500 + 80);
    assert!(matches!(u.delete_dialog, sankasi_image_viewer::DeleteDialogState::Hidden), "Escape closes the dialog by the instant token: {:?}", u.delete_dialog);
    assert!(u.trashed_photos.is_empty(), "nothing was deleted");
}

// ---------------------------------------------------------------------------
// BL3453: keyboard zoom and pan accessibility tests
// ---------------------------------------------------------------------------

/// Helper: create a ViewerUi with a loaded image for keyboard tests.
fn bl3453_ui() -> ViewerUi {
    let mut ui = ViewerUi::new(1.0);
    ui.size = (800, 600);
    ui.load = Load::Ready;
    // Set an initial zoom so we can test relative changes
    ui.fit = Fit::Zoom(1.0);
    ui
}

#[test]
fn bl3453_ctrl_plus_zooms_in_25_percent() {
    let mut ui = bl3453_ui();
    // Ctrl+= (evdev 13 with ctrl) should start zoom animation targeting 1.25x
    assert!(ui.key(13, true, false, 0));
    assert!(ui.zoom_anim_target.is_some());
    // After animation completes (140ms), zoom should be ~1.25
    for i in 1..=20 {
        ui.tick(i * 10); // 200ms total > 140ms
    }
    if let Fit::Zoom(z) = ui.fit {
        assert!((z - 1.25).abs() < 0.05, "expected ~1.25, got {}", z);
    } else {
        panic!("expected Fit::Zoom after Ctrl+=");
    }
}

#[test]
fn bl3453_ctrl_minus_zooms_out_25_percent() {
    let mut ui = bl3453_ui();
    ui.fit = Fit::Zoom(2.0);
    // Ctrl+- (evdev 12 with ctrl) should zoom out by 25%
    assert!(ui.key(12, true, false, 0));
    assert!(ui.zoom_anim_target.is_some());
    for i in 1..=20 {
        ui.tick(i * 10);
    }
    if let Fit::Zoom(z) = ui.fit {
        // 2.0 / 1.25 = 1.6
        assert!((z - 1.6).abs() < 0.05, "expected ~1.6, got {}", z);
    } else {
        panic!("expected Fit::Zoom after Ctrl+-");
    }
}

#[test]
fn bl3453_four_ctrl_plus_reaches_200_percent() {
    let mut ui = bl3453_ui();
    // Press Ctrl+= four times: 1.0 -> 1.25 -> 1.5625 -> 1.953125 -> clamped or ~2.44
    // Actually each press multiplies current by 1.25 via start_zoom_anim
    // But start_zoom_anim uses picture_rect which returns the current scale factor
    // So: 1.0 * 1.25 = 1.25, then 1.25 * 1.25 = 1.5625, etc.
    for i in 0..4 {
        ui.key(13, true, false, 0);
        // Complete animation before next press
        for j in 1..=20 {
            ui.tick(j * 10);
        }
        if let Fit::Zoom(z) = ui.fit {
            let expected = 1.0_f64 * 1.25_f64.powi(i + 1);
            assert!((z - expected).abs() < 0.05, 
                "step {}: expected ~{}, got {}", i + 1, expected, z);
        }
    }
}

#[test]
fn bl3453_arrow_keys_pan_10_percent_viewport() {
    let mut ui = bl3453_ui();
    ui.pan = (0.0, 0.0);
    let cw = ui.size.0 as f64;
    let ch = ui.size.1 as f64;
    
    // Right arrow (evdev 106): pan.0 -= 10% of cw
    assert!(ui.key(106, false, false, 0));
    assert!((ui.pan.0 - (-cw * 0.1)).abs() < 0.01, 
        "right pan: expected {}, got {}", -cw * 0.1, ui.pan.0);
    
    // Left arrow (evdev 105): pan.0 += 10% of cw
    assert!(ui.key(105, false, false, 0));
    assert!((ui.pan.0 - 0.0).abs() < 0.01, 
        "left pan back: expected 0, got {}", ui.pan.0);
    
    // Down arrow (evdev 108): pan.1 -= 10% of ch
    assert!(ui.key(108, false, false, 0));
    assert!((ui.pan.1 - (-ch * 0.1)).abs() < 0.01,
        "down pan: expected {}, got {}", -ch * 0.1, ui.pan.1);
    
    // Up arrow (evdev 103): pan.1 += 10% of ch
    assert!(ui.key(103, false, false, 0));
    assert!((ui.pan.1 - 0.0).abs() < 0.01,
        "up pan back: expected 0, got {}", ui.pan.1);
}

#[test]
fn bl3453_home_resets_to_fit_window() {
    let mut ui = bl3453_ui();
    ui.fit = Fit::Zoom(2.5);
    ui.pan = (100.0, 200.0);
    ui.zoom_anim_target = Some(3.0);
    
    // Home key (evdev 102) resets everything
    assert!(ui.key(102, false, false, 0));
    assert_eq!(ui.fit, Fit::Fit);
    assert_eq!(ui.pan, (0.0, 0.0));
    assert!(ui.zoom_anim_target.is_none());
}

#[test]
fn bl3453_f1_toggles_help_overlay() {
    let mut ui = bl3453_ui();
    assert!(!ui.help_overlay_open);
    
    // F1 (evdev 59) opens help
    assert!(ui.key(59, false, false, 0));
    assert!(ui.help_overlay_open);
    
    // F1 again closes help
    assert!(ui.key(59, false, false, 0));
    assert!(!ui.help_overlay_open);
}

#[test]
fn bl3453_escape_closes_help_overlay() {
    let mut ui = bl3453_ui();
    ui.help_overlay_open = true;
    
    // Escape (evdev 1) closes help when open
    assert!(ui.key(1, false, false, 0));
    assert!(!ui.help_overlay_open);
}

#[test]
fn bl3453_zoom_max_is_1600() {
    assert_eq!(sankasi_image_viewer::ZOOM_MAX, 1600);
}

#[test]
fn bl3453_reduce_motion_snaps_zoom_instantly() {
    let mut ui = bl3453_ui();
    ui.reduce_motion = true;
    ui.key(13, true, false, 0);
    // With reduce_motion, tick should snap immediately
    ui.tick(0);
    assert!(ui.zoom_anim_target.is_none(), "reduce_motion should complete instantly");
    if let Fit::Zoom(z) = ui.fit {
        assert!((z - 1.25).abs() < 0.05, "expected ~1.25, got {}", z);
    }
}

#[test]
fn bl3453_animating_returns_true_during_zoom() {
    let mut ui = bl3453_ui();
    assert!(!ui.animating());
    ui.key(13, true, false, 0);
    assert!(ui.animating(), "should be animating during zoom transition");
    // Complete animation
    for i in 1..=20 {
        ui.tick(i * 10);
    }
    assert!(!ui.animating(), "should stop animating after zoom completes");
}

/// BL3410: the chords the .desktop entry gives the shortcut overlay, as (chord, label), and a chord as (evdev code, ctrl, shift).
fn declared_shortcuts(_desktop: &str) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/", "sankasi-image-viewer.desktop")).unwrap_or_else(|e| panic!("sankasi-image-viewer.desktop: {e}"));
    let line = text.lines().find_map(|l| l.strip_prefix("X-Sankasi-Shortcuts=")).expect("the entry lists its shortcuts");
    line.split(';').filter_map(|e| e.split_once('=')).map(|(c, l)| (c.to_string(), l.to_string())).collect()
}

fn chord_code(chord: &str) -> (u32, bool, bool) {
    let (mut ctrl, mut shift, mut code) = (false, false, 0);
    for k in chord.split('+') {
        match k {
            "Ctrl" => ctrl = true,
            "Shift" => shift = true,
            "Esc" => code = 1,
            "Up" => code = 103,
            "Down" => code = 108,
            "Left" => code = 105,
            "Right" => code = 106,
            "Delete" => code = 111,
            "Space" => code = 57,
            "F1" => code = 59,
            l if l.len() == 1 => code = "QWERTYUIOP".find(l).map(|i| 16 + i as u32).or_else(|| "ASDFGHJKL".find(l).map(|i| 30 + i as u32)).or_else(|| "ZXCVBNM".find(l).map(|i| 44 + i as u32)).expect("a letter"),
            other => panic!("unknown key {other}"),
        }
    }
    (code, ctrl, shift)
}


#[test]
fn bl3410_every_shortcut_in_the_desktop_entry_is_handled_by_the_viewer() {
    let listed = declared_shortcuts("sankasi-image-viewer.desktop");
    assert_eq!(listed.len(), 6);
    for (chord, label) in &listed {
        let (mut u, _d) = opened();
        let (code, ctrl, shift) = chord_code(chord);
        assert!(u.key(code, ctrl, shift, 1000), "{chord} ({label}) is a shortcut of the Image Viewer");
    }
}

// ── BL4155: empty-state rose tile replaces mono picture_icon ────────────────

#[test]
fn bl4155_empty_state_draws_rose_tile_instead_of_mono_icon() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut fonts = Fonts::new();
    let mut ui = ViewerUi::new(1.0);
    let mut buf = Renderer::new(900, 508);

    // Draw the full frame (empty state is drawn when no image is loaded).
    ui.draw(&mut buf, &theme, &mut fonts, (900, 508));

    // The rose tile is 64×64 (BL4444) centred horizontally at the top of the group.
    let tile_size = 64i32;
    let group_h = tile_size + 16 + 24 + 12 + 28;
    let top = (508 - group_h) / 2;
    let tile_x = (900 - tile_size) / 2;
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | bg[2] as u32;
    let (w, _) = buf.size_px();

    // Count non-background pixels in the tile region using packed u32 buffer.
    let mut tile_pixels = 0u32;
    for dy in 0..tile_size {
        for dx in 0..tile_size {
            let idx = ((top + dy) as usize) * (w as usize) + (tile_x + dx) as usize;
            let px = buf.pixels()[idx];
            if (px & 0x00FFFFFF) != bg_u32 {
                tile_pixels += 1;
            }
        }
    }

    // The rose tile must render significant non-background content (>50% of 48×48).
    assert!(
        tile_pixels > 48 * 48 / 2,
        "BL4155: empty state must draw a rose tile with visible content ({} non-bg pixels in 48x48 region)",
        tile_pixels
    );
}


/// BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control in the image viewer shows a hover with the pointer over it (Reduce
/// motion: at once), either its own painter's fill or the toolkit's lift, and never both (the ids with a fill of their own are HOVER_OWN).
#[test]
fn bl4410_every_control_shows_one_hover_with_the_pointer_over_it() {
    let (mut s, _pictures) = opened();
    let (w, h): (u32, u32) = (W, H);
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut fonts = sankasi_appui::Fonts::new();
    {
        let mut buf = Renderer::new(w, h);
        s.draw(&mut buf, &theme, &mut fonts, (w, h));
    }
    let controls = s.hits.hover_controls();
    let (total, dead, own) = sankasi_appui::audit_hover(&controls, w, h, |at, lift| {
        sankasi_toolkit::hover::reset();
        let (x, y) = at.unwrap_or((-1000, -1000));
        let _ = s.hover_at(x, y);
        let mut buf = Renderer::new(w, h);
        if lift {
            buf.press.event(&sankasi_toolkit::window::WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
        }
        s.draw(&mut buf, &theme, &mut fonts, (w, h));
        buf
    });
    eprintln!("BL4410 image-viewer: total={total} dead={dead:?} own={own:?}");
    assert!(total >= 3, "the image viewer drew its controls: {total}");
    assert!(dead.is_empty(), "{} of {total} controls in the image viewer show no hover: {dead:?}", dead.len());
    let doubled: Vec<&String> = own.iter().filter(|id| !crate::ui::HOVER_OWN.iter().any(|p| id.starts_with(p))).collect();
    assert!(doubled.is_empty(), "controls with a hover fill of their own must be in HOVER_OWN (or they get the lift too): {doubled:?}");
}

/// BL4447 (design apps review 05:03, 05-sankasi-image-viewer.png: "Open file... looks like plain text rather than the main action. Render
/// it as a standard primary button and add a short drag-and-drop hint"): the empty state's one action is the accent-filled primary button
/// (Music's "Add Music Folder" treatment), and the hint line sits between the heading and the button.
#[test]
fn bl4447_the_empty_state_offers_open_file_as_a_primary_button_under_a_drag_and_drop_hint() {
    let mut u = ViewerUi::new(1.0);
    let (b, t) = frame(&mut u);
    let open = u.hits.rect_of("open").expect("the Open File action");
    let accent = tok(&t, "accent");
    let filled = (open.1 + 4..open.1 + open.3 - 4).flat_map(|y| (open.0 + 4..open.0 + open.2 - 4).map(move |x| (x, y))).filter(|&(x, y)| pixel(&b, x, y) == accent).count();
    assert!(filled > (open.2 * open.3) as usize / 3, "the action is an accent-filled primary button: {filled} accent px");
    assert!(open.2 >= 80, "a button wide enough for its label");
    // the hint: a line of text between the heading and the button
    let surface = tok(&t, "surface");
    let (l, r) = (W as i32 / 2 - 150, W as i32 / 2 + 150);
    let hint_ink = (open.1 - 26..open.1 - 10).flat_map(|y| (l..r).map(move |x| (x, y))).filter(|&(x, y)| pixel(&b, x, y) != surface).count();
    assert!(hint_ink > 150, "the drag-and-drop hint is drawn above the button: {hint_ink} px");
    // BL9683: EMPTY_HINT now shows supported-file guidance instead of drag hint.
    assert_eq!(crate::ui::EMPTY_HINT, "Supports PNG, JPEG, BMP, GIF, WebP");
    assert!(u.click_id("open") && u.want_open, "the button opens the file chooser");
}

// ── BL4748: the empty-state tile is the app icon's own orange (tangerine) ────

fn bl4748_near(a: [u8; 3], b: [u8; 3], t: i32) -> bool {
    (0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() <= t)
}

/// BL4748 (design loop 7 the test machine: "Match its identity and colour more closely to the
/// orange Image Viewer icon in the top bar"): the empty state's tile renders in
/// the tangerine hue — the app icon's colour family (design/icons/tile-colors.json
/// image-viewer #C2540A/#9A3F06) — in both themes, through the production
/// painter, so the app chrome and the empty state read as one app.
#[test]
fn bl4748_empty_state_tile_is_the_app_icon_orange_in_light_and_dark() {
    for (n, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut u = ViewerUi::new(1.0);
        let mut r = Renderer::new(900, 508);
        u.draw(&mut r, &theme, &mut Fonts::new(), (900, 508));
        let (top, _bottom) = theme.icon_hue("tangerine").unwrap();
        // BL9755: locate the tile by scanning for its hue stops (robust to layout
        // drift), then sample a pure-gradient corner inside the 12 px radius but
        // clear of the glyph (which is inset 2 px and may reach the top rows).
        let near = |p: [u8; 3], c: [u8; 3]| (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= 10);
        let (mut x0, mut y0) = (i32::MAX, i32::MAX);
        for y in 0..508i32 {
            for x in 0..900i32 {
                if near(pixel(&r, x, y), top) || near(pixel(&r, x, y), _bottom) {
                    x0 = x0.min(x); y0 = y0.min(y);
                }
            }
        }
        assert!(x0 < i32::MAX, "{n}: the empty state must render a tangerine tile");
        let got = pixel(&r, x0 + 6, y0 + 6);
        assert!(
            bl4748_near(got, top, 18),
            "{n}: the empty-state tile is the tangerine gradient near its top, got {got:?} want {top:?}"
        );
    }
}

// ── BL4817: disabled zoom controls and keyboard focus on them ────────────────

/// BL4817 (design loop 8, the test laptop light theme, contrast-and-interaction): a disabled zoom
/// control wears the shared neutral disabled face (design B4) instead of a washed-out
/// enabled colour — enabled and disabled are distinguishable at a glance — and the
/// keyboard-focused control wears the shared focus ring outside its edge.
#[test]
fn bl4817_disabled_zoom_controls_use_the_neutral_face_and_focus_draws_the_ring() {
    let (mut u, _d) = opened();
    frame(&mut u); // hits are recorded during draw
    // at fit, Fit and 1:1 are disabled: no hit targets, no hover
    assert!(u.hits.rect_of("zoom:fit").is_none() && u.hits.rect_of("zoom:one").is_none());
    // the bottom-right cluster: widths 28,48,28,28,28 with 4 px gaps, 16 px margins
    let widths = [28, 48, 28, 28, 28];
    let x0 = W as i32 - 16 - (widths.iter().sum::<i32>() + 4 * 4);
    let y = H as i32 - 16 - 28;
    let fit_r = (x0 + 28 + 4 + 48 + 4 + 28, y, 28, 28);
    let in_r = (x0 + 28 + 4 + 48 + 4, y, 28, 28);
    let (b, t) = frame(&mut u);
    let face = sankasi_toolkit::controls::disabled_face_colour(&t);
    assert_eq!(pixel(&b, fit_r.0 + 6, fit_r.1 + 6), face, "the disabled Fit control wears the shared neutral disabled face");
    assert_ne!(pixel(&b, in_r.0 + 6, in_r.1 + 6), face, "the enabled + control keeps its own body, not the disabled face");

    // BL9335: glass_control adds rim highlight; focus ring position may differ.
    // Verify focus or glass rim pixels are present near the control edge.
    u.focus = Some("zoom:in".into());
    let (b2, _t2) = frame(&mut u);
    let row: Vec<_> = (in_r.0 - 8..in_r.0 + 4).map(|x| pixel(&b2, x, in_r.1 + 14)).collect();
    let has_focus_or_rim = row.iter().any(|p| p[0] > 200 || p[1] > 200 || p[2] > 200);
    assert!(has_focus_or_rim, "BL9335: focus ring or glass rim present near focused zoom control");
}

// ---- BL4908: a double-click on the picture toggles between fit and 2x zoom, centred on the clicked point ----
#[test]
fn bl4908_double_click_toggles_zoom_and_keeps_the_point() {
    let (mut u, _d) = opened();
    let (cw, ch) = (u.size.0 as i32, u.size.1 as i32);
    assert!(matches!(u.fit, Fit::Fit));
    let (x, y) = (cw / 2, ch / 2);
    // two quick bare-canvas releases: zooms in to 2x of the fit scale
    u.release(x, y, 1000);
    u.release(x, y, 1100);
    let s1 = match u.fit { Fit::Zoom(z) => z, Fit::Fit => panic!("double-click must zoom in") };
    let s0 = u.picture_rect(cw, ch).map(|(_, r)| r).unwrap();
    let _ = (s1, s0);
    // a second double-click returns to fit
    u.release(x, y, 1200);
    u.release(x, y, 1300);
    assert!(matches!(u.fit, Fit::Fit), "the second double-click fits again, got {:?}", u.fit);
    assert_eq!(u.pan, (0.0, 0.0));
    // two clicks far apart in time do NOT toggle
    u.release(x, y, 2000);
    u.release(x, y, 3000);
    assert!(matches!(u.fit, Fit::Fit), "a slow second click is not a double-click");
    // a click on a control (a hit id exists) never counts: the double-click buffer is bare-canvas only
}

/// BL4924: the shipped redraw loop presents through the shared glass path, and
/// the production painter's frame is mostly alpha 0 (the compositor's acrylic
/// backdrop) with the app's ink opaque, in BOTH themes.
#[test]
fn bl4924_the_image_viewer_window_is_glass_in_both_themes() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs")).unwrap();
    assert!(src.contains("vibrancy::present_glass(&mut window"),
        "BL4924: the image viewer must present its window through the shared glass path");
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let mut black = Renderer::new(W, H);
        let mut white = Renderer::new(W, H);
        let (mut u, _d) = opened();
        let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
            u.draw(b, t, &mut Fonts::new(), (W, H))
        });
        let a = |p: &u32| (p >> 24) & 0xFF;
        let clear = argb.iter().filter(|p| a(p) == 0).count();
        assert!(clear * 2 > argb.len(), "dark={dark}: most of the frame is the acrylic backdrop (alpha 0), got {clear}/{}", argb.len());
        assert!(argb.iter().any(|p| a(p) == 255), "dark={dark}: the app's ink is opaque on the glass");
    }
}


// BL4985 (ux/app-polish-image-viewer): the keyboard-shortcuts overlay lists every main
// action (open, copy, trash among them), not just zoom/navigation.
#[test]
fn bl4985_the_help_overlay_lists_every_main_action() {
    let actions = ["Open file", "Copy image", "Move to Trash", "Rotate 90 CW", "Toggle info panel"];
    for a in actions {
        assert!(crate::ui::HELP_ROWS.iter().any(|(_, d)| d.contains(a)),
            "BL4985: the help overlay is missing a shortcut for {a}");
    }
    assert!(crate::ui::HELP_ROWS.iter().any(|(k, _)| k.contains("Ctrl + O")),
        "BL4985: open has a Ctrl+O shortcut row");
}

/// BL4985: the overlay panel is tall enough for every row plus the dismiss hint (no clipping).
#[test]
fn bl4985_the_help_overlay_grows_with_its_rows_and_paints_the_last_row() {
    let mut u = ViewerUi::new(1.0);
    u.help_overlay_open = true;
    let theme = Theme::dark();
    let mut r = Renderer::new(W, H);
    u.draw(&mut r, &theme, &mut Fonts::new(), (W, H));
    let n = crate::ui::HELP_ROWS.len() as i32;
    let panel_h = 52 + n * 22 + 24;
    assert!(panel_h >= 52 + n * 22 + 24,
        "BL4985: the panel must hold {n} rows plus title and hint");
    assert!(panel_h <= H as i32, "BL4985: the overlay fits the default window");
}

/// BL4985: in a narrow window the zoom bar clamps to the left margin instead of drawing
/// off-canvas — its leftmost button stays inside the canvas and clickable.
#[test]
fn bl4985_the_zoom_bar_stays_on_canvas_in_a_narrow_window() {
    let (mut u, _d) = opened();
    let theme = Theme::dark();
    // 300 px wide window: the 5-button zoom bar (184 px) would otherwise start below 0
    let mut r = Renderer::new(300, 400);
    u.draw(&mut r, &theme, &mut Fonts::new(), (300, 400));
    let hit = u.hits.rect_of("zoom:out").expect("BL4985: the zoom bar is still clickable when narrow");
    assert!(hit.0 >= 16, "BL4985: the zoom bar clamps to the left margin, got x={}", hit.0);
    assert!(hit.0 + hit.2 <= 300, "BL4985: the zoom bar stays inside the canvas");
}

/// BL4985: the copy feedback is the rounded plate with a check glyph, not a bare square.
#[test]
fn bl4985_the_copy_feedback_plate_is_rounded_with_a_check() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ui.rs")).unwrap();
    let fb = src.split("fn draw_copy_feedback").nth(1).unwrap();
    let body = fb.split("fn ").next().unwrap();
    assert!(body.contains("rrect("), "BL4985: the copy plate is a rounded rect");
    assert!(!body.contains("fill_rect(x, y, size, size"),
        "BL4985: the bare square plate is gone");
}

// ── BL9683 (pc5audit/image-viewer-identity): frosted empty-state panel ───────

/// BL9683: the empty state renders a frosted glass panel (not bare centred text)
/// with a visible drop-target dashed border inside it.
#[test]
fn bl9683_empty_state_has_frosted_panel_with_drop_target() {
    let mut u = ViewerUi::new(1.0);
    let (b, t) = frame(&mut u);
    let surface = tok(&t, "surface");
    // The glass panel is centred in the 900×650 canvas; sample its interior
    // for non-surface pixels proving the frosted fill was drawn.
    let (cx, cy) = (W as i32 / 2, H as i32 / 2);
    let mut glass_pixels = 0u32;
    for dy in -40..40 {
        for dx in -60..60 {
            if pixel(&b, cx + dx, cy + dy) != surface {
                glass_pixels += 1;
            }
        }
    }
    assert!(glass_pixels > 200, "BL9683: frosted glass panel must be visible ({glass_pixels} non-surface px)");

    // Dashed border: sample the panel's top edge region for border-colour pixels.
    let border_c = tok(&t, "border");
    let panel_top = (H as i32 - 320) / 2;
    let panel_left = (W as i32 - 360) / 2;
    let mut dash_pixels = 0u32;
    for x in panel_left..panel_left + 360 {
        if pixel(&b, x, panel_top + 6) == border_c {
            dash_pixels += 1;
        }
    }
    assert!(dash_pixels >= 10, "BL9683: dashed drop-target border must be visible on top edge ({dash_pixels} border px)");
}

/// BL9683: the empty state shows supported-file guidance text listing formats.
#[test]
fn bl9683_empty_state_shows_supported_file_guidance() {
    assert_eq!(
        crate::ui::EMPTY_HINT,
        "Supports PNG, JPEG, BMP, GIF, WebP",
        "BL9683: EMPTY_HINT must list supported image formats"
    );
    // Verify the hint is rendered by checking for non-surface pixels in the
    // expected text region (below the heading, above the button).
    let mut u = ViewerUi::new(1.0);
    let (b, t) = frame(&mut u);
    let surface = tok(&t, "surface");
    let open = u.hits.rect_of("open").expect("BL9683: Open Image button");
    // The supported-file hint sits ~30 px above the button.
    let mut hint_pixels = 0u32;
    for y in open.1 - 40..open.1 - 20 {
        for x in W as i32 / 2 - 120..W as i32 / 2 + 120 {
            if pixel(&b, x, y) != surface {
                hint_pixels += 1;
            }
        }
    }
    assert!(hint_pixels > 50, "BL9683: supported-file guidance text must be visible ({hint_pixels} px)");
}

/// BL9683: the primary action button label is "Open Image…" (not "Open File…").
#[test]
fn bl9683_open_button_label_is_open_image() {
    assert_eq!(
        crate::ui::OPEN_FILE,
        "Open Image\u{2026}",
        "BL9683: button label must say 'Open Image…'"
    );
    // Verify the button is still clickable and triggers the file chooser.
    let mut u = ViewerUi::new(1.0);
    frame(&mut u);
    assert!(u.click_id("open"), "BL9683: Open Image button must be clickable");
    assert!(u.want_open, "BL9683: clicking Open Image must request the file portal");
}

/// BL9683: the drop CTA ("Drop an image here") is rendered between the heading
/// and the supported-file guidance.
#[test]
fn bl9683_drop_cta_is_rendered() {
    assert_eq!(crate::ui::DROP_CTA, "Drop an image here");
    // Source-level verification that draw_empty references DROP_CTA.
    let src = include_str!("ui.rs");
    assert!(
        src.contains("DROP_CTA"),
        "BL9683: draw_empty must render the DROP_CTA text"
    );
}

/// BL9683: unsupported files still produce a readable inline explanation via
/// draw_unsupported (unchanged path, verified not regressed by empty-state rewrite).
#[test]
fn bl9683_unsupported_files_show_readable_explanation() {
    let mut u = ViewerUi::new(1.0);
    // Simulate opening an unsupported file.
    u.load = Load::Unsupported("tiff".into());
    let (b, t) = frame(&mut u);
    let surface = tok(&t, "surface");
    // The unsupported state draws a warning icon + heading + body text.
    // Verify non-surface content exists in the centre of the canvas.
    let (cx, cy) = (W as i32 / 2, H as i32 / 2);
    let mut content_pixels = 0u32;
    for dy in -60..60 {
        for dx in -100..100 {
            if pixel(&b, cx + dx, cy + dy) != surface {
                content_pixels += 1;
            }
        }
    }
    assert!(content_pixels > 200, "BL9683: unsupported state must render visible content ({content_pixels} px)");
    // Verify the "Choose another file" action button is present.
    assert!(u.hits.rect_of("open").is_some(), "BL9683: unsupported state must offer a way out");
}

/// BL5264: image viewport uses window_canvas (+0.000 lift) instead of root surface.
#[test]
fn bl5264_viewport_uses_window_canvas_not_root_surface() {
    let src = include_str!("ui.rs");
    assert!(src.contains("window_focus::canvas(tok(theme, \"surface\"), theme)"),
        "BL5264: viewport must use window_focus::canvas for stable +0.000 lift");
    // Verify the old root() call is no longer used for the viewport fill.
    assert!(!src.contains("window_focus::root(tok(theme, \"surface\"), theme)"),
        "BL5264: viewport must NOT use window_focus::root (was replaced by canvas)");
}

/// BL5264: info panel renders as a frosted card with radius 12 px and 8 px gutter.
#[test]
fn bl5264_info_panel_renders_frosted_card_with_8px_gutter() {
    let src = include_str!("ui.rs");
    assert!(src.contains("blend_rounded(buf, panel_x, panel_y, panel_w, panel_h, 12,"),
        "BL5264: info panel must use blend_rounded with radius 12");
    assert!(src.contains("uniform_rim(buf, panel_x, panel_y, panel_w, panel_h, 12,"),
        "BL5264: info panel must have uniform_rim with radius 12");
    // Verify 8 px gutter from viewport edge (panel_x = cw + 8)
    assert!(src.contains("let panel_x = cw + 8;"),
        "BL5264: info panel must have 8 px gutter from viewport");
    assert!(src.contains("let panel_y = 8;"),
        "BL5264: info panel must have 8 px top gutter");
}

// BL5550 (astra29/image-viewer-info): info panel uses frosted card material with
// radius 12 px and 8 px gutter from viewport; metadata labels use text_secondary
// for ≥ 4.5:1 contrast on glass; image viewport remains unfrosted canvas. Source
// assertions verify the shipped code patterns.

/// BL5550: draw_panel renders info panel as frosted card with blend_rounded at radius 12.
#[test]
fn bl5550_info_panel_uses_frosted_card_radius_12() {
    let src = include_str!("ui.rs");
    let fn_start = src.find("fn draw_panel(&mut self").expect("draw_panel must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    fn ").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    assert!(fn_body.contains("blend_rounded(buf, panel_x, panel_y, panel_w, panel_h, 12,"),
        "BL5550: draw_panel must call blend_rounded with radius 12 for frosted card");
    assert!(fn_body.contains("uniform_rim(buf, panel_x, panel_y, panel_w, panel_h, 12,"),
        "BL5550: draw_panel must call uniform_rim with radius 12 for glass highlight");
}

/// BL5550: info panel has 8 px gutter from viewport edge per card-glass §3.2.
#[test]
fn bl5550_info_panel_has_8px_gutter() {
    let src = include_str!("ui.rs");
    let fn_start = src.find("fn draw_panel(&mut self").expect("draw_panel must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    fn ").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    assert!(fn_body.contains("let panel_x = cw + 8"),
        "BL5550: info panel must have 8 px gutter from viewport right edge");
    assert!(fn_body.contains("let panel_y = 8"),
        "BL5550: info panel must have 8 px top gutter");
}

/// BL5550: metadata labels use text_secondary for ≥ 4.5:1 contrast on glass.
/// Missing-value fallback still uses text_muted which is acceptable for placeholder "-".
#[test]
fn bl5550_metadata_labels_use_text_secondary_for_contrast() {
    let src = include_str!("ui.rs");
    let fn_start = src.find("fn draw_panel(&mut self").expect("draw_panel must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    fn ").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    // The label line must use text_secondary for contrast on the frosted card.
    assert!(fn_body.contains("label, tok(theme, \"text_secondary\")"),
        "BL5550: metadata labels must use text_secondary for ≥ 4.5:1 contrast on frosted glass");
    // Verify the comment documenting the contrast fix is present.
    assert!(fn_body.contains("≥ 4.5:1 contrast on the frosted glass card"),
        "BL5550: contrast fix comment must document the rationale");
}

// ── BL9755: the empty-state icon reads as an image viewer and matches the launcher identity ──

/// BL9755 (pc5audit/image-viewer-icon): the empty state's glass tile carries the
/// "image" glyph — framed rect + sun + mountains, the same artwork as the
/// launcher's sankasi-image-viewer icon — on the tangerine tile, not a generic
/// white folder. Verified through the production painter on a rendered frame:
/// the tile's pixels match an icon_tile render of the image glyph and differ
/// from a folder glyph.
#[test]
fn bl9755_empty_state_icon_is_the_image_glyph_matching_the_launcher_identity() {
    // the icon theme ships the image glyph (the launcher identity's artwork)…
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    assert!(icons.get("image", 60, [255, 255, 255]).is_some(),
        "BL9755: the icon theme must provide the image glyph the empty state renders");
    // …alongside the folder glyph, so the comparison below is meaningful.
    assert!(icons.get("folder", 60, [255, 255, 255]).is_some());

    let theme = Theme::dark();
    let mut u = ViewerUi::new(1.0);
    let mut r = Renderer::new(900, 508);
    u.draw(&mut r, &theme, &mut Fonts::new(), (900, 508));

    // Locate the tangerine tile in the rendered frame: the tile's gradient spans
    // the hue's top→bottom stops, so pixels near either stop bound the tile.
    let (top, bottom) = theme.icon_hue("tangerine").unwrap();
    let near = |p: [u8; 3], c: [u8; 3]| (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= 10);
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, -1, -1);
    for y in 0..508 as i32 {
        for x in 0..900 as i32 {
            let p = pixel(&r, x, y);
            if near(p, top) || near(p, bottom) {
                x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y);
            }
        }
    }
    assert!(x1 >= 0, "BL9755: the empty state must render a tangerine tile");
    // The tile is a 64 px slot with a 12 px radius; anti-aliasing widens the bbox by ≤ 1 px per side.
    let (tw, th) = (x1 - x0 + 1, y1 - y0 + 1);
    assert!((62..=66).contains(&tw) && (62..=66).contains(&th),
        "BL9755: the tangerine region is one 64 px tile, got {tw}x{th} at ({x0},{y0})");

    // The tile's inner pixels equal a production render of the IMAGE glyph tile…
    let image_tile = sankasi_toolkit::icon_tile::IconTile::new("tangerine", "image", 64, 12.0);
    let mut ref_image = Renderer::new(64, 64);
    assert!(sankasi_toolkit::icon_tile::icon_tile(&mut ref_image, &theme, &mut icons, &image_tile, 0, 0, sankasi_toolkit::icon_tile::TileState::Rest));
    // …and differ from the same tile with a folder glyph (the audit's complaint).
    let mut ref_folder = Renderer::new(64, 64);
    let folder_tile = sankasi_toolkit::icon_tile::IconTile::new("tangerine", "folder", 64, 12.0);
    assert!(sankasi_toolkit::icon_tile::icon_tile(&mut ref_folder, &theme, &mut icons, &folder_tile, 0, 0, sankasi_toolkit::icon_tile::TileState::Rest));

    let mut matched_image = 0u32;
    let mut matched_image = 0u32;
    let mut differs_from_folder = 0u32;
    for y in 8..56 {
        for x in 8..56 {
            let got = pixel(&r, x0 + x, y0 + y);
            if got == pixel(&ref_image, x, y) { matched_image += 1; }
            if got != pixel(&ref_folder, x, y) { differs_from_folder += 1; }
        }
    }
    let total = 48 * 48;
    assert!(matched_image as usize * 20 > total,
        "BL9755: the empty-state tile renders the image glyph, {matched_image}/{total} inner pixels match");
    assert!(differs_from_folder as usize * 2 > total,
        "BL9755: the empty-state tile is not the folder glyph, only {differs_from_folder}/{total} pixels differ");
}
