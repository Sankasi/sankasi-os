//! BL2974 (docs/design/music.md 10): the media-key toast measured on real frames at scale 1 and 2, its lifecycle (2 s, 140 ms in, 80 ms
//! out, instant with Reduce motion) and the metadata it is made from.
use super::*;
use crate::state::{CompositorState, CoverPixels, HudKind, HudOsd, OutputConfig, TrackToast};
use crate::session::mpris::{art_path, take_toast, toast_from};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "TOAST".into(), physical_size: (1920, 1080), ..Default::default() });
    s.windows_dark = true;
    s.display_modes.reduced_motion = false;
    s
}

fn toast(cover: Option<[u8; 3]>) -> TrackToast {
    let side = 128;
    let cover = cover.map(|c| Arc::new(CoverPixels { side, rgba: (0..side * side).flat_map(|_| [c[0], c[1], c[2], 255]).collect() }));
    TrackToast { title: "Blue in Green".into(), artist: "Miles Davis".into(), cover }
}

fn show(s: &mut CompositorState, t: TrackToast, ms: u64) {
    s.hud_osd = Some(HudOsd { kind: HudKind::Track(t), at: Instant::now() - Duration::from_millis(ms), drawn: true });
}

fn frame(s: &CompositorState, scale: u32) -> (Vec<u8>, u32, u32) {
    let (w, h) = (1920 * scale, 1080 * scale);
    let mut p = vec![255u8; (w * h * 4) as usize];
    draw_hud(&mut p, w, h, scale, s);
    (p, w, h)
}

fn pix(p: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [p[i], p[i + 1], p[i + 2]]
}

fn close(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}

#[test]
fn the_toast_is_88_px_tall_centred_with_its_bottom_edge_120_px_above_the_output() {
    for scale in [1u32, 2] {
        let mut s = state();
        show(&mut s, toast(Some([200, 30, 30])), 600);
        let (p, w, h) = frame(&s, scale);
        let (rx, ry, rw, rh) = toast_rect(w, h, scale, 220.max(12 + 64 + 12 + 100 + 12));
        assert_eq!(rh, 88 * scale);
        assert_eq!(ry + rh, h - 120 * scale, "120 px from the bottom");
        assert_eq!(rx * 2 + rw, w, "centred");
        // the middle of the card is the dark glass, well inside the pill the frame was white: it changed
        let c = pix(&p, w, rx + rw / 2, ry + 4 * scale);
        assert!(c.iter().map(|v| *v as i32).sum::<i32>() < 400, "{c:?}");
        // above the card nothing but its soft shadow: far above is untouched white
        assert_eq!(pix(&p, w, rx + rw / 2, ry - 100 * scale), [255, 255, 255]);
    }
}

#[test]
fn the_cover_is_64_px_12_px_in_with_a_6_px_radius_and_the_text_is_12_px_right_of_it() {
    let mut s = state();
    show(&mut s, toast(Some([200, 30, 30])), 600);
    let (p, w, h) = frame(&s, 1);
    // the card's left edge: scan the row through the cover's middle for the first red pixel
    let row = h - 120 - 88 + 44;
    let red = |x: u32| close(pix(&p, w, x, row), [200, 30, 30], 6);
    let x0 = (0..w).find(|&x| red(x)).expect("a cover");
    let x1 = (x0..w).find(|&x| !red(x)).unwrap();
    assert_eq!(x1 - x0, 64, "64 px cover");
    // 12 px from the card's edge: the card is `pad + 64 + pad + text + pad` wide and centred
    let top = h - 120 - 88 + 12;
    assert!(close(pix(&p, w, x0 + 32, top + 32), [200, 30, 30], 6));
    assert!(!close(pix(&p, w, x0, top), [200, 30, 30], 30), "rounded corner");
    assert!(close(pix(&p, w, x0 + 6, top + 6), [200, 30, 30], 12) || close(pix(&p, w, x0 + 8, top + 8), [200, 30, 30], 6));
    // text begins 12 px after the cover: ink (not glass) in the title row, none in the gap
    let title_row = h - 120 - 88 + 44 - 12;
    let glass = pix(&p, w, x1 + 3, title_row);
    assert!((x1 + 12..x1 + 120).any(|x| (title_row - 8..title_row + 8).any(|y| pix(&p, w, x, y).iter().map(|v| *v as i32).sum::<i32>() > glass.iter().map(|v| *v as i32).sum::<i32>() + 150)));
    assert!((x1 + 1..x1 + 11).all(|x| (title_row - 8..title_row + 8).all(|y| close(pix(&p, w, x, y), glass, 12))), "12 px gap");
}

#[test]
fn without_a_cover_a_quiet_square_stands_in() {
    let mut s = state();
    show(&mut s, toast(None), 600);
    let (p, w, h) = frame(&s, 1);
    let (rx, ry, ..) = toast_rect(w, h, 1, 220);
    let glass = pix(&p, w, rx + 4, ry + 44);
    let tile = pix(&p, w, rx + 12 + 32, ry + 12 + 32);
    assert_ne!(tile, glass);
}

#[test]
fn the_toast_stays_2_s_fades_in_over_140_ms_and_out_over_80_ms() {
    let s = |ms| HudOsd { kind: HudKind::Track(toast(None)), at: Instant::now() - Duration::from_millis(ms), drawn: true };
    assert_eq!(s(0).total(), 2000);
    assert_eq!(HudOsd { kind: HudKind::Layout("x".into()), at: Instant::now(), drawn: true }.total(), 1420, "the layout pill is unchanged");
    let a = |ms| s(ms).look(false).map(|l| l.0);
    assert!(a(10).unwrap() < 0.2);
    assert!((a(70).unwrap() - 0.5).abs() < 0.12);
    assert_eq!(a(300), Some(1.0));
    assert_eq!(a(1900), Some(1.0));
    assert!(a(1960).unwrap() < 0.6, "going out");
    assert_eq!(a(2010), None);
    assert!(s(1990).remaining_ms() <= 10);
    // Reduce motion: instant on, instant off, still 2 s
    assert_eq!(s(10).look(true), Some((1.0, 1.0)));
    assert_eq!(s(1999).look(true), Some((1.0, 1.0)));
    assert_eq!(s(2001).look(true), None);
}

#[test]
fn a_second_key_while_it_is_up_restarts_the_dwell_without_entering_again() {
    let mut s = state();
    show(&mut s, toast(None), 1500);
    let mut t2 = toast(None);
    t2.title = "So What".into();
    s.show_hud(HudKind::Track(t2));
    let o = s.hud_osd.as_ref().unwrap();
    assert!(o.at.elapsed().as_millis() >= 139 && o.at.elapsed().as_millis() < 400, "{}", o.at.elapsed().as_millis());
    assert_eq!(o.look(false).map(|l| l.0), Some(1.0));
}

#[test]
fn the_toast_is_made_from_the_mpris_metadata_and_the_cover_file_is_decoded() {
    use zbus::zvariant::{OwnedValue, Value};
    let d = std::env::temp_dir().join(format!("bl2974-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let png = d.join("my cover.png");
    image::RgbaImage::from_pixel(40, 40, image::Rgba([10, 200, 30, 255])).save(&png).unwrap();
    let mut md: HashMap<String, Value<'_>> = HashMap::new();
    md.insert("xesam:title".into(), Value::from("Blue in Green"));
    md.insert("xesam:artist".into(), Value::from(vec!["Miles Davis".to_string(), "Bill Evans".to_string()]));
    md.insert("mpris:artUrl".into(), Value::from(format!("file://{}", png.display().to_string().replace(' ', "%20"))));
    let mut props: HashMap<String, OwnedValue> = HashMap::new();
    props.insert("Metadata".into(), OwnedValue::try_from(Value::from(md)).unwrap());
    props.insert("PlaybackStatus".into(), OwnedValue::try_from(Value::from("Playing")).unwrap());
    let t = toast_from(&props).expect("a toast");
    assert_eq!((t.title.as_str(), t.artist.as_str()), ("Blue in Green", "Miles Davis"));
    let c = t.cover.expect("the cover");
    assert_eq!(c.side, 128);
    let mid = ((64 * 128 + 64) * 4) as usize;
    assert!(close([c.rgba[mid], c.rgba[mid + 1], c.rgba[mid + 2]], [10, 200, 30], 3));
    // no title, no toast
    let mut none = HashMap::new();
    none.insert("PlaybackStatus".to_string(), OwnedValue::try_from(Value::from("Stopped")).unwrap());
    assert!(toast_from(&none).is_none());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_art_url_is_a_file_path_and_the_inbox_hands_a_toast_over_once() {
    assert_eq!(art_path("file:///home/a%20b/c.png").as_deref(), Some("/home/a b/c.png"));
    assert_eq!(art_path("/x/y.jpg").as_deref(), Some("/x/y.jpg"));
    assert_eq!(art_path("https://x/y.png"), None);
    assert!(take_toast().is_none());
    *crate::session::mpris::TOAST.lock().unwrap() = Some(toast(None));
    assert_eq!(take_toast().map(|t| t.title), Some("Blue in Green".into()));
    assert!(take_toast().is_none());
}
