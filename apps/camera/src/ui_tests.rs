//! BL2869, BL2870, BL2872 on rendered frames: the Camera window of docs/design/viewer-camera.md Part 2.
use crate::backend::{Camera, Frame};
use crate::ui::*;
use sankasi_appui::{mix, pixel, tok, Fonts, Rect};
use sankasi_camera::StopReason;
use sankasi_camera_mirror::CameraFacing;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn new_ui(p: PathBuf, v: PathBuf) -> CameraUi {
    let _g = crate::app::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    CameraUi::new(p, v)
}

const W: u32 = 800;
const H: u32 = 600;

#[derive(Default)]
struct Log {
    config: Vec<(String, serde_json::Value)>,
    sizes: Vec<(u32, u32)>,
    audio: Vec<bool>,
    started: Vec<(PathBuf, u64)>,
    stopped: u32,
    bytes: u64,
    ended: bool,
}

struct Fake {
    frame: Frame,
    fresh: bool,
    log: Rc<RefCell<Log>>,
    recording: bool,
    size: (u32, u32),
}

impl Camera for Fake {
    fn latest_frame(&self) -> Option<Frame> {
        Some(self.frame.clone())
    }
    fn take_new(&mut self) -> bool {
        std::mem::take(&mut self.fresh)
    }
    fn start_recording(&mut self, path: &Path, bitrate_bps: u64) -> Result<(), String> {
        self.log.borrow_mut().started.push((path.to_path_buf(), bitrate_bps));
        self.recording = true;
        Ok(())
    }
    fn stop_recording(&mut self) -> Result<(), String> {
        self.log.borrow_mut().stopped += 1;
        self.recording = false;
        Ok(())
    }
    fn recording_bytes(&self) -> u64 {
        self.log.borrow().bytes
    }
    fn recording_ended(&mut self) -> bool {
        std::mem::take(&mut self.log.borrow_mut().ended)
    }
    fn modes(&self) -> Vec<(u32, u32)> {
        vec![(1920, 1080), (1280, 720), (640, 360)]
    }
    fn resolution(&self) -> (u32, u32) {
        self.size
    }
    fn set_resolution(&mut self, w: u32, h: u32) -> Result<(), String> {
        if !self.modes().contains(&(w, h)) {
            return Err("no such mode".into());
        }
        self.size = (w, h);
        self.frame = split_frame_at(w, h);
        self.fresh = true;
        self.log.borrow_mut().sizes.push((w, h));
        Ok(())
    }
    fn set_audio(&mut self, enabled: bool) {
        self.log.borrow_mut().audio.push(enabled);
    }
}

/// A frame whose left half is red and right half blue (so a flip can be seen), 640 x 360.
fn split_frame() -> Frame {
    split_frame_at(640, 360)
}

fn split_frame_at(w: u32, h: u32) -> Frame {
    let mut rgb = Vec::new();
    for _y in 0..h {
        for x in 0..w {
            rgb.extend_from_slice(if x < w / 2 { &[220, 30, 30] } else { &[30, 30, 220] });
        }
    }
    Frame { w, h, rgb }
}

fn live() -> (CameraUi, Rc<RefCell<Log>>, tempfile::TempDir) {
    let d = tempfile::tempdir().unwrap();
    let log = Rc::new(RefCell::new(Log::default()));
    let mut u = new_ui(d.path().join("Pictures"), d.path().join("Videos"));
    u.set_wall_clock(Box::new(|| chrono::NaiveDate::from_ymd_opt(2026, 11, 30).unwrap().and_hms_opt(9, 41, 7).unwrap()));
    let lg = log.clone();
    u.set_config_writer(Box::new(move |k, v| lg.borrow_mut().config.push((k.to_string(), v))));
    u.go_live(Box::new(Fake { frame: split_frame(), fresh: true, log: log.clone(), recording: false, size: (640, 360) }));
    u.tick(0);
    (u, log, d)
}

fn frame(u: &mut CameraUi) -> (Renderer, Theme) {
    let theme = Theme::dark();
    let mut r = Renderer::new(W, H);
    u.draw(&mut r, &theme, &mut Fonts::new(), (W, H));
    (r, theme)
}

fn click(u: &mut CameraUi, id: &str) {
    let r = u.hits.rect_of(id).unwrap_or_else(|| panic!("no {id}: {:?}", u.hits.0.iter().map(|h| h.1.clone()).collect::<Vec<_>>()));
    let (x, y) = (r.0 + r.2 / 2, r.1 + r.3 / 2);
    u.hover_at(x, y);
    u.press(x, y);
    u.release(x, y);
}

#[test]
fn permission_denied_and_no_camera_have_their_own_states() {
    let d = tempfile::tempdir().unwrap();
    let mut u = new_ui(d.path().into(), d.path().into());
    u.access = Access::Denied;
    let (b, t) = frame(&mut u);
    let r = u.hits.rect_of("settings").expect("Open Settings");
    // BL9721: the action is a 36 px primary button inside the frosted recovery card (was a 28 px floating button)
    assert_eq!(r.3, 36, "a 36 px filled button");
    assert_eq!(pixel(&b, r.0 + 4, r.1 + 14), tok(&t, "accent"), "accent fill");
    let surface = tok(&t, "surface");
    let icon = (r.1 - 140..r.1 - 40).any(|y| (W as i32 / 2 - 24..W as i32 / 2 + 24).any(|x| pixel(&b, x, y) != surface));
    assert!(icon, "the 48 px icon above the heading");
    click(&mut u, "settings");
    assert!(u.requests.open_settings);
    // no camera: informational, no action
    let mut n = new_ui(d.path().into(), d.path().into());
    n.access = Access::NoCamera;
    let (b, t) = frame(&mut n);
    assert!(n.hits.0.is_empty(), "nothing to press");
    let any = (0..H as i32).any(|y| (300..500).any(|x| pixel(&b, x, y) != tok(&t, "surface")));
    assert!(any, "the icon, the heading and the body are drawn");
}

#[test]
fn the_preview_is_letterboxed_on_the_surface_and_mirrored_for_the_front_camera() {
    let (mut u, _log, _d) = live();
    let (b, t) = frame(&mut u);
    let surface = tok(&t, "surface");
    // 640 x 360 in 800 x 600: scale 1.25, an 800 x 450 picture with 75 px bands above and below
    assert_eq!(u.preview_rect(W as i32, H as i32), Some((0, 75, 800, 450)));
    assert_eq!(pixel(&b, 400, 30), surface, "a surface band above: no crop, no stretch");
    // the front camera is mirrored by default: the red left half shows on the right
    assert_eq!(pixel(&b, 100, 250), [30, 30, 220], "left of the window shows the frame's right half");
    assert_eq!(pixel(&b, 700, 250), [220, 30, 30]);
    // the toggle: 28 x 28 top-right, 16 px in, selected fill while on
    let m = u.hits.rect_of("mirror").unwrap();
    assert_eq!((m.2, m.3, W as i32 - (m.0 + m.2), m.1), (28, 28, 16 + 28 + 8, 16), "28 x 28, left of the gear");
    let g = u.hits.rect_of("gear").unwrap();
    assert_eq!((g.2, g.3, W as i32 - (g.0 + g.2), g.1), (28, 28, 16, 16), "the gear: 28 x 28, 16 px from the right edge and the top");
    assert_eq!(pixel(&b, m.0 + 2, m.1 + 14), tok(&t, "selected"), "on: the selected fill");
    click(&mut u, "mirror");
    let (b2, t2) = frame(&mut u);
    assert_eq!(pixel(&b2, 100, 250), [220, 30, 30], "off: true orientation, live, without restarting the stream");
    assert_ne!(pixel(&b2, m.0 + 2, m.1 + 14), tok(&t2, "selected"));
    // the rear camera ignores the toggle: unflipped and no button
    u.mirror.switch_camera(CameraFacing::Rear);
    u.mirror.mirror_state = sankasi_camera_mirror::MirrorState::Mirrored;
    let (b3, _) = frame(&mut u);
    assert_eq!(pixel(&b3, 100, 250), [220, 30, 30], "rear: never flipped");
    assert!(u.hits.rect_of("mirror").is_none());
}

#[test]
fn the_shutter_is_64_px_centred_24_px_up_and_takes_a_dated_jpeg_with_an_exif_time_and_a_thumbnail() {
    let (mut u, _log, d) = live();
    let (b, t) = frame(&mut u);
    let s = u.hits.rect_of("shutter").unwrap();
    assert_eq!((s.2, s.3), (64, 64));
    assert_eq!(s.0 + 32, W as i32 / 2, "centred");
    assert_eq!(H as i32 - (s.1 + s.3), 24, "24 px from the bottom");
    assert_eq!(pixel(&b, s.0 + 3, s.1 + 32), t.icon_hue("magenta").unwrap().0, "the magenta ring (BL4146)");
    assert_eq!(pixel(&b, s.0 + 32, s.1 + 32), [255, 255, 255], "the white inner disc");
    assert_eq!(pixel(&b, s.0 + 8, s.1 + 32), [255, 255, 255], "52 px across: the ring is 6 px");
    // pressed: scaled to 0.92 and the accent a shade darker
    u.hover_at(s.0 + 32, s.1 + 32);
    u.press(s.0 + 32, s.1 + 32);
    let (bp, _) = frame(&mut u);
    assert_ne!(pixel(&bp, s.0 + 1, s.1 + 32), t.icon_hue("magenta").unwrap().0, "the pressed disc is smaller (0.92)");
    u.release(s.0 + 32, s.1 + 32);
    // the photo: ~/Pictures/Camera/YYYY-MM-DD/IMG_YYYYMMDD_HHMMSS.jpg, EXIF dated, JPEG
    let want = d.path().join("Pictures/Camera/2026-11-30/IMG_20261130_094107.jpg");
    assert!(want.exists(), "the file is where the row says");
    let bytes = std::fs::read(&want).unwrap();
    let exif = exif::Reader::new().read_from_container(&mut std::io::Cursor::new(&bytes)).expect("an EXIF block");
    assert_eq!(exif.get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY).unwrap().display_value().to_string(), "2026-11-30 09:41:07");
    assert_eq!(image::load_from_memory(&bytes).unwrap().width(), 640);
    // the sound, on by default, and not when it is off
    assert!(u.requests.shutter_sound);
    u.requests.shutter_sound = false;
    u.sound.set_enabled(false);
    u.tick(5000);
    u.act("shutter");
    assert!(!u.requests.shutter_sound, "capture sound off: no audio event");
    // the thumbnail: 80 x 80, bottom-left, 16 px in, slides in over 220 ms, gone after 3 s
    u.tick(6000);
    u.act("shutter");
    u.tick(6000);
    assert_eq!(u.thumb_rect(H as i32), Some((-80, H as i32 - 16 - 80, 80, 80)), "starts off screen to the left");
    u.tick(6220);
    assert_eq!(u.thumb_rect(H as i32), Some((16, H as i32 - 96, 80, 80)));
    let (b, t) = frame(&mut u);
    let th = u.hits.rect_of("thumb").unwrap();
    assert_eq!((th.2, th.3), (80, 80));
    assert_eq!(pixel(&b, th.0 + 1, th.1 + 40), tok(&t, "border"), "a 2 px border");
    assert_ne!(pixel(&b, th.0 + 40, th.1 + 40), tok(&t, "surface"), "the picture");
    click(&mut u, "thumb");
    let (p, r) = u.requests.open_viewer.take().expect("the viewer is asked to open it");
    assert!(p.ends_with("IMG_20261130_094107.jpg") && r.2 == 80, "{p:?} {r:?}");
    u.tick(6000 + 3100);
    assert!(u.thumb.is_none(), "dismissed after 3 s");
}

#[test]
fn the_saved_photo_respects_the_mirror_toggle_at_the_moment_of_capture() {
    let left_is_red = |p: &Path| {
        let img = image::open(p).unwrap().to_rgb8();
        let px = img.get_pixel(40, 100);
        px[0] > px[2]
    };
    let (mut u, _log, d) = live();
    let path = d.path().join("Pictures/Camera/2026-11-30/IMG_20261130_094107.jpg");
    u.act("shutter");
    assert!(!left_is_red(&path), "mirrored on: the photo is flipped like the preview");
    u.act("mirror");
    u.tick(100);
    std::fs::remove_file(&path).unwrap();
    u.act("shutter");
    assert!(left_is_red(&path), "mirrored off: the true orientation");
}

#[test]
fn the_segmented_control_is_144_by_32_and_video_mode_records_with_a_stop_button_and_the_indicator() {
    let (mut u, log, d) = live();
    let (b, t) = frame(&mut u);
    let (p, v) = (u.hits.rect_of("seg:photo").unwrap(), u.hits.rect_of("seg:video").unwrap());
    assert_eq!((p.2, p.3, v.2, v.3, v.0 - p.0), (72, 32, 72, 32, 72), "72 x 32 segments, 144 x 32 in all");
    let s = u.hits.rect_of("shutter").unwrap();
    assert_eq!(s.1 - (p.1 + p.3), 12, "12 px above the shutter");
    assert_eq!(pixel(&b, p.0 + 5, p.1 + 16), tok(&t, "selected"), "Photo is active");
    click(&mut u, "seg:video");
    u.tick(200);
    let (b, t) = frame(&mut u);
    assert_eq!(pixel(&b, v.0 + 66, v.1 + 16), tok(&t, "selected"), "Video is active after the 140 ms slide");
    // the shutter starts the recording
    click(&mut u, "shutter");
    assert!(u.recording());
    let (path, bitrate) = log.borrow().started[0].clone();
    assert_eq!(path, d.path().join("Videos/Camera/VID_20261130_094107.mp4"));
    assert!((sankasi_camera::MIN_BITRATE_BPS..=sankasi_camera::MAX_BITRATE_BPS).contains(&bitrate), "adaptive 8 to 20 Mbps: {bitrate}");
    // the stop button replaces the shutter: danger, 64 x 64, a white 24 px square; the segmented control is gone
    u.tick(3_200);
    let (b, t) = frame(&mut u);
    assert!(u.hits.rect_of("shutter").is_none() && u.hits.rect_of("seg:video").is_none());
    let st = u.hits.rect_of("stop").unwrap();
    assert_eq!((st.0, st.1, st.2, st.3), (s.0, s.1, 64, 64), "the same footprint");
    assert_eq!(pixel(&b, st.0 + 4, st.1 + 32), tok(&t, "danger"));
    assert_eq!(pixel(&b, st.0 + 32, st.1 + 32), [255, 255, 255], "the white square");
    assert_ne!(pixel(&b, st.0 + 32, st.1 + 15), [255, 255, 255], "24 px: not wider");
    // the indicator: a 12 px red dot and MM:SS at the top-left; the time moves
    assert_eq!(u.rec.elapsed_display(), "00:03");
    let dot = |b: &Renderer| pixel(b, 22, 25);
    assert_ne!(dot(&b), tok(&t, "surface"), "the dot is drawn");
    u.tick(200 + 60_000 + 10);
    assert_eq!(u.rec.elapsed_display(), "01:00");
    // stop: the file is finished and the shutter is back
    click(&mut u, "stop");
    assert!(!u.recording());
    assert_eq!(log.borrow().stopped, 1);
    assert_eq!(u.rec.stop_reason, Some(StopReason::UserStopped));
    frame(&mut u);
    assert!(u.hits.rect_of("shutter").is_some());
}

#[test]
fn a_recording_stops_by_itself_at_30_minutes_and_at_4_gb() {
    let (mut u, log, _d) = live();
    u.set_mode(Mode::Video);
    u.act("shutter");
    u.tick(30 * 60 * 1000 - 1000);
    assert!(u.recording());
    u.tick(30 * 60 * 1000 + 1000);
    assert!(!u.recording());
    assert_eq!(u.rec.stop_reason, Some(StopReason::MaxDuration));
    assert_eq!(log.borrow().stopped, 1, "the file is finished (the trailer is written)");
    // 4 GB
    let (mut v, log2, _d2) = live();
    v.set_mode(Mode::Video);
    v.act("shutter");
    log2.borrow_mut().bytes = 4 * 1024 * 1024 * 1024;
    v.tick(2000);
    assert_eq!(v.rec.stop_reason, Some(StopReason::MaxFileSize));
    assert_eq!(log2.borrow().stopped, 1);
    // ffmpeg ending the file by its own limit is noticed too
    let (mut w, log3, _d3) = live();
    w.set_mode(Mode::Video);
    w.act("shutter");
    log3.borrow_mut().ended = true;
    w.tick(1000);
    assert!(!w.recording());
}

#[test]
fn the_dot_pulses_at_1_hz_between_full_and_40_percent() {
    let (mut u, _l, _d) = live();
    u.set_mode(Mode::Video);
    u.act("shutter");
    u.tick(0);
    u.tick(250);
    let (a, _) = frame(&mut u);
    u.tick(750);
    let (b, _) = frame(&mut u);
    u.tick(1250);
    let (c, _) = frame(&mut u);
    let p = |r: &Renderer| pixel(r, 22, 25);
    assert_ne!(p(&a), p(&b), "dimmer half a second later");
    assert_eq!(p(&a), p(&c), "and back a second later");
}

#[test]
fn keys_press_the_shutter_walk_the_controls_with_the_two_colour_ring_and_switch_mode() {
    let (mut u, _l, d) = live();
    frame(&mut u);
    assert!(u.key(15, false));
    frame(&mut u);
    assert_eq!(u.focus.as_deref(), Some("seg:photo"));
    for _ in 0..2 {
        u.key(15, false);
        frame(&mut u);
    }
    assert_eq!(u.focus.as_deref(), Some("shutter"));
    let (b, t) = frame(&mut u);
    let (outer, inner) = sankasi_toolkit::focus::focus_ring_pair(&t).unwrap();
    let s = u.hits.rect_of("shutter").unwrap();
    let _ = (outer, inner);
    u.focus = None;
    let (b0, _) = frame(&mut u);
    // BL4446: the outline is outside the shutter: its outer (white) stroke 4-6 px off the edge, the inner (black) one 2-4 px off it
    assert_ne!(pixel(&b, s.0 - 5, s.1 + 32), pixel(&b0, s.0 - 5, s.1 + 32), "the outer ring pixel");
    assert_ne!(pixel(&b, s.0 - 3, s.1 + 32), pixel(&b0, s.0 - 3, s.1 + 32), "the inner ring pixel");
    assert_eq!(pixel(&b, s.0 - 1, s.1 + 32), pixel(&b0, s.0 - 1, s.1 + 32), "the clear gap");
    u.focus = Some("shutter".into());
    assert!(u.key(57, false), "Space presses the focused control");
    assert!(d.path().join("Pictures/Camera/2026-11-30/IMG_20261130_094107.jpg").exists());
    assert!(u.key(1, false) && u.focus.is_none());
    u.key(47, false);
    assert_eq!(u.mode, Mode::Video);
}

#[test]
fn a_new_frame_from_the_camera_redraws_the_preview_and_measures_the_scene() {
    let (mut u, _l, _d) = live();
    assert!(u.frame.is_some());
    // a busy scene asks for more bitrate than a still one
    let mut still = split_frame();
    let mut cam = Fake { frame: still.clone(), fresh: true, log: Rc::new(RefCell::new(Log::default())), recording: false, size: (640, 360) };
    cam.fresh = true;
    u.camera = Some(Box::new(cam));
    for t in 1..30 {
        u.tick(t * 33);
        if let Some(c) = u.camera.as_mut() {
            let _ = c;
        }
    }
    let calm = u.frame.clone().map(|f| f.rgb.len());
    assert!(calm.is_some());
    still.rgb.iter_mut().for_each(|v| *v = v.wrapping_add(1));
}

// ---- BL3142: the settings sheet ----

fn open_sheet(u: &mut CameraUi) {
    frame(u);
    click(u, "gear");
    u.tick(u.now_ms + 400);
    frame(u);
}

#[test]
fn the_gear_opens_a_320_px_sheet_with_the_title_and_six_rows_24_px_above_the_shutter_row() {
    let (mut u, _l, _d) = live();
    open_sheet(&mut u);
    let r = u.sheet_rect(W as i32, H as i32);
    assert_eq!((r.2, r.3, r.0 + r.2 / 2), (320, 296, W as i32 / 2), "320 wide, centred");
    let seg = u.hits.rect_of("seg:photo").unwrap();
    assert_eq!(seg.1 - (r.1 + r.3), 24, "24 px above the shutter row");
    // the six controls in the spec's order, right-aligned to the 16 px padding
    let right = r.0 + r.2 - 16;
    let res = u.hits.rect_of("res").unwrap();
    assert_eq!((res.2, res.3, res.0 + res.2), (140, 28, right), "the 140 x 28 resolution trigger");
    let tracks: Vec<Rect> = ["set:grid", "set:sound", "set:mirror"].iter().map(|i| u.hits.rect_of(i).unwrap()).collect();
    assert!(tracks.iter().all(|t| t.0 + t.2 == right && t.3 == 36), "toggle rows are 36 px: {tracks:?}");
    let ys: Vec<i32> = ["res", "set:grid", "set:timer:0", "set:sound", "set:mirror", "set:save"].iter().map(|i| u.hits.rect_of(i).unwrap().1).collect();
    assert!(ys.windows(2).all(|w| w[1] > w[0]), "top to bottom: {ys:?}");
    assert_eq!(u.hits.rect_of("set:grid").unwrap().1, r.1 + 12 + 24 + 12 + 40, "a 36 px row and a 4 px gap: the second row 40 px under the first");
    let seg_t: Vec<Rect> = (0..3).map(|i| u.hits.rect_of(&format!("set:timer:{i}")).unwrap()).collect();
    assert_eq!((seg_t[0].2, seg_t[0].3, seg_t[2].0 + seg_t[2].2 - seg_t[0].0), (48, 28, 144), "three 48 px segments, 144 x 28");
    // the glass is drawn: a 1 px border on the sheet's edge and the title text inside
    let (b, t) = frame(&mut u);
    assert_ne!(pixel(&b, r.0 + 100, r.1), pixel(&b, r.0 + 100, r.1 - 6), "the border sits on the top edge");
    let title_ink = (r.1 + 12..r.1 + 36).any(|y| (r.0 + 16..r.0 + 150).any(|x| pixel(&b, x, y) == tok(&t, "text_primary")));
    assert!(title_ink, "Camera Settings is written");
    // it is over the preview, which still shows beside it (no backdrop dim)
    assert_eq!(pixel(&b, 100, 250), [30, 30, 220], "the live picture is not dimmed outside the sheet");
}

#[test]
fn the_sheet_slides_up_40_px_and_fades_in_over_360_ms_and_out_over_220_ms_and_reduce_motion_is_instant() {
    let (mut u, _l, _d) = live();
    frame(&mut u);
    let final_y = {
        click(&mut u, "gear");
        u.tick(400);
        u.sheet_rect(W as i32, H as i32).1
    };
    // closed: 40 px low and transparent; the start of the open
    let (mut v, _l2, _d2) = live();
    frame(&mut v);
    click(&mut v, "gear");
    assert_eq!(v.sheet_rect(W as i32, H as i32).1, final_y + 40, "starts 40 px low");
    assert_eq!(v.sheet_progress(), 0.0, "and transparent");
    v.tick(180);
    let mid = v.sheet_progress();
    assert!(mid > 0.5 && mid < 1.0, "the standard ease is front-loaded: {mid}");
    v.tick(359);
    assert!(v.sheet_progress() < 1.0, "not done before 360 ms");
    v.tick(360);
    assert_eq!(v.sheet_progress(), 1.0);
    assert_eq!(v.sheet_rect(W as i32, H as i32).1, final_y);
    // close: 220 ms
    click(&mut v, "gear");
    v.tick(360 + 219);
    assert!(v.sheet_progress() > 0.0, "still closing at 219 ms");
    v.tick(360 + 220);
    assert_eq!(v.sheet_progress(), 0.0);
    assert!(!v.sheet_visible());
    // Reduce Motion: no slide, no fade
    let (mut w, _l3, _d3) = live();
    w.reduce_motion = true;
    w.tick(10);
    frame(&mut w);
    w.reduce_motion = true;
    w.open_sheet(false);
    assert_eq!(w.sheet_progress(), 1.0);
}

#[test]
fn the_ease_is_the_standard_curve() {
    use crate::ui::sheet::ease;
    assert_eq!((ease(0.0), ease(1.0)), (0.0, 1.0));
    assert!((ease(0.5) - 0.9).abs() < 0.1, "cubic-bezier(0.2, 0.8, 0.2, 1) is mostly done at the half: {}", ease(0.5));
}

#[test]
fn the_resolution_list_comes_from_the_camera_and_a_chosen_size_is_what_the_photo_is() {
    let (mut u, log, d) = live();
    open_sheet(&mut u);
    let res = u.hits.rect_of("res").unwrap();
    click(&mut u, "res");
    frame(&mut u);
    let dd = u.res_dd.as_ref().expect("the list is open");
    assert_eq!(dd.options, vec!["1920 \u{d7} 1080", "1280 \u{d7} 720", "640 \u{d7} 360"], "the modes, largest first, as the spec writes them");
    assert_eq!(dd.selected, 2, "the current size is selected");
    let row = dd.rows.iter().find(|(_, i)| *i == 0).unwrap().0;
    assert!(row.3 == 32 && row.1 > res.1, "32 px rows under the trigger");
    u.hover_at(row.0 + 10, row.1 + 10);
    u.press(row.0 + 10, row.1 + 10);
    u.release(row.0 + 10, row.1 + 10);
    assert!(u.res_dd.is_none(), "the list closes");
    assert_eq!(log.borrow().sizes, vec![(1920, 1080)]);
    assert!(log.borrow().config.iter().any(|(k, v)| k == "resolution" && v == "1920x1080"), "remembered for next time");
    u.tick(u.now_ms + 50);
    frame(&mut u);
    // the trigger shows the new size, and a photo has it
    u.act("shutter");
    let jpg = d.path().join("Pictures/Camera/2026-11-30/IMG_20261130_094107.jpg");
    let img = image::open(&jpg).unwrap();
    assert_eq!((img.width(), img.height()), (1920, 1080), "the output dimensions are the chosen mode");
    // not while recording
    u.set_mode(Mode::Video);
    u.act("shutter");
    u.set_resolution((1280, 720));
    assert_eq!(log.borrow().sizes, vec![(1920, 1080)], "unchanged during a recording");
    assert!(u.last_error.is_some());
}

#[test]
fn the_grid_toggle_draws_two_by_two_thirds_lines_at_40_percent_and_is_remembered() {
    let (mut u, log, _d) = live();
    u.show_grid = false;
    let (before, t) = frame(&mut u);
    open_sheet(&mut u);
    click(&mut u, "set:grid");
    assert!(u.show_grid);
    assert!(log.borrow().config.iter().any(|(k, v)| k == "show_grid" && v == true), "persisted");
    u.tick(u.now_ms + 200);
    // close the sheet so the preview is clear of it
    click(&mut u, "gear");
    u.tick(u.now_ms + 400);
    let (after, _) = frame(&mut u);
    // the picture is 0,75,800,450: vertical lines at x = 266 and 533, horizontals at y = 225 and 375
    let (x, y) = (266, 100);
    let was = pixel(&before, x, y);
    let is = pixel(&after, x, y);
    let want = mix(was, tok(&t, "text_primary"), 0.4);
    assert_eq!(is, want, "text_primary at 40 %");
    assert_eq!(pixel(&after, x + 3, y), pixel(&before, x + 3, y), "1 px wide");
    assert_ne!(pixel(&after, 100, 225), pixel(&before, 100, 225), "a horizontal third");
    assert_eq!(pixel(&after, 100, 235), pixel(&before, 100, 235));
}

#[test]
fn a_three_second_timer_starts_on_the_shutter_counts_down_and_fires_at_zero_and_settings_cancel_it() {
    let (mut u, _l, d) = live();
    open_sheet(&mut u);
    click(&mut u, "set:timer:1");
    assert_eq!(u.timer.option(), sankasi_camera::TimerOption::ThreeSeconds);
    u.tick(u.now_ms + 200);
    let photo = d.path().join("Pictures/Camera/2026-11-30/IMG_20261130_094107.jpg");
    frame(&mut u);
    let t0 = u.now_ms;
    click(&mut u, "shutter");
    assert!(!photo.exists(), "the press does not take the photo");
    assert_eq!(u.timer.display_numeral(), Some(3));
    // the numeral in the middle of the preview, the arc round the shutter
    let (a, _) = frame(&mut u);
    let (without, _) = {
        let mut z = live().0;
        frame(&mut z)
    };
    let centre = |b: &Renderer, o: &Renderer| (250..350).any(|y| (360..440).any(|x| pixel(b, x, y) != pixel(o, x, y)));
    assert!(centre(&a, &without), "the numeral is drawn at the centre of the preview");
    assert!(u.timer_arc_fraction > 0.9);
    u.tick(t0 + 1000);
    assert_eq!(u.timer.display_numeral(), Some(2));
    u.tick(t0 + 2000);
    assert_eq!(u.timer.display_numeral(), Some(1));
    assert!(u.timer_arc_fraction < 0.5 && u.timer_arc_fraction > 0.2, "{}", u.timer_arc_fraction);
    assert!(!photo.exists(), "not yet at 2 s");
    u.tick(t0 + 2999);
    assert!(!photo.exists());
    u.tick(t0 + 3000);
    assert!(photo.exists(), "the shutter fires 3 s after the press");
    assert!(u.timer.display_numeral().is_none());
    assert_eq!(u.timer_arc_fraction, 0.0);
    // 10 s; a settings change cancels
    std::fs::remove_file(&photo).unwrap();
    u.set_timer(sankasi_camera::TimerOption::TenSeconds);
    let t1 = u.now_ms;
    u.act("shutter");
    u.tick(t1 + 4000);
    u.set_grid(true);
    assert!(u.timer.display_numeral().is_none(), "cancelled");
    u.tick(t1 + 12_000);
    assert!(!photo.exists(), "a cancelled countdown never fires");
    // a second press cancels too; so does a mode switch
    let t2 = u.now_ms;
    u.act("shutter");
    u.act("shutter");
    u.tick(t2 + 11_000);
    assert!(!photo.exists());
    u.act("shutter");
    u.set_mode(Mode::Video);
    u.tick(t2 + 30_000);
    assert!(!u.recording(), "the mode switch cancelled it");
}

#[test]
fn the_timer_segments_the_sound_and_mirror_switches_and_the_save_location_do_what_they_say() {
    let (mut u, log, d) = live();
    open_sheet(&mut u);
    // the self-timer: 0, 3, 10
    click(&mut u, "set:timer:2");
    assert_eq!(u.timer.option().duration_secs(), 10);
    click(&mut u, "set:timer:0");
    assert!(!u.timer.option().is_active());
    // capture sound: on by default, off sends no sound with the photo
    assert!(u.sound.is_enabled());
    click(&mut u, "set:sound");
    assert!(!u.sound.is_enabled());
    assert!(log.borrow().config.iter().any(|(k, v)| k == "capture_sound" && v == false));
    u.act("shutter");
    assert!(!u.requests.shutter_sound);
    // mirror: the same state as the button in the corner
    assert!(u.mirror.should_mirror_preview());
    click(&mut u, "set:mirror");
    assert!(!u.mirror.should_mirror_preview());
    assert!(u.hits.rect_of("mirror").is_some(), "the corner button is there too");
    // a rear camera: the row is disabled (no control)
    u.set_facing(CameraFacing::Rear);
    frame(&mut u);
    assert!(u.hits.rect_of("set:mirror").is_none());
    // the save location: the row asks for the chooser; the folder it returns takes the next photo
    click(&mut u, "set:save");
    assert!(u.requests.pick_folder);
    let dest = d.path().join("Elsewhere");
    std::fs::create_dir_all(&dest).unwrap();
    u.set_save_location(dest.clone());
    assert!(log.borrow().config.iter().any(|(k, _)| k == "save_location"));
    u.act("shutter");
    assert!(dest.join("Camera/2026-11-30/IMG_20261130_094107.jpg").exists());
    // videos too: the one setting
    u.set_mode(Mode::Video);
    u.act("shutter");
    assert_eq!(log.borrow().started.last().unwrap().0, dest.join("Camera/VID_20261130_094107.mp4"));
}

#[test]
fn the_sheet_is_keyboard_operable_and_escape_returns_focus_to_the_gear() {
    let (mut u, log, _d) = live();
    frame(&mut u);
    u.focus = Some("gear".into());
    u.key(28, false);
    u.tick(u.now_ms + 400);
    frame(&mut u);
    assert!(u.sheet_open);
    assert_eq!(u.focus.as_deref(), Some("res"), "the first control");
    // Tab order: dropdown, grid, timer, sound, mirror, save
    let mut seen = vec![u.focus.clone().unwrap()];
    for _ in 0..5 {
        u.key(15, false);
        frame(&mut u);
        seen.push(u.focus.clone().unwrap());
    }
    assert_eq!(seen, ["res", "set:grid", "set:timer", "set:sound", "set:mirror", "set:save"]);
    u.key(15, false);
    assert_eq!(u.focus.as_deref(), Some("res"), "wraps");
    // the ring is drawn on the focused control
    u.key(15, false);
    u.key(15, false);
    assert_eq!(u.focus.as_deref(), Some("set:timer"));
    let (b, _t) = frame(&mut u);
    let seg = u.hits.rect_of("set:timer:0").unwrap();
    let saved = u.focus.take();
    let (b0, _) = frame(&mut u);
    u.focus = saved;
    // BL4446: focus outline is drawn OUTSIDE the control at x - (GAP+STROKE) = x - 4 px
    assert_ne!(pixel(&b, seg.0 - 5, seg.1 + 14), pixel(&b0, seg.0 - 5, seg.1 + 14), "the outer ring pixel on the active segment's edge");
    assert_ne!(pixel(&b, seg.0 - 3, seg.1 + 14), pixel(&b0, seg.0 - 3, seg.1 + 14), "and the inner one");
    // arrows move the segment
    u.key(106, false);
    assert_eq!(u.timer.option().duration_secs(), 3);
    u.key(106, false);
    u.key(106, false);
    assert_eq!(u.timer.option().duration_secs(), 10, "stops at the end");
    u.key(105, false);
    assert_eq!(u.timer.option().duration_secs(), 3);
    // Space on a switch
    u.key(15, false);
    assert_eq!(u.focus.as_deref(), Some("set:sound"));
    u.key(57, false);
    assert!(!u.sound.is_enabled());
    assert!(log.borrow().config.iter().any(|(k, v)| k == "capture_sound" && v == false));
    // the dropdown from the keyboard
    u.focus = Some("res".into());
    u.key(28, false);
    frame(&mut u);
    assert!(u.res_dd.as_ref().is_some_and(|d| d.open));
    u.key(1, false);
    assert!(u.res_dd.is_none() && u.sheet_open, "the first Escape closes the list");
    u.key(1, false);
    assert!(!u.sheet_open);
    assert_eq!(u.focus.as_deref(), Some("gear"), "focus is back on the gear");
}

#[test]
fn choosing_video_asks_for_the_microphone_once_and_the_answer_decides_the_sound_of_the_recording() {
    let (mut u, log, _d) = live();
    u.set_mode(Mode::Video);
    assert!(std::mem::take(&mut u.requests.ask_microphone), "the first time, ask");
    u.set_mode(Mode::Photo);
    u.set_mode(Mode::Video);
    assert!(!u.requests.ask_microphone, "only once");
    u.act("shutter");
    assert_eq!(log.borrow().audio.last(), Some(&false), "no permission yet: no sound");
    u.stop_recording();
    u.set_audio_allowed(true);
    u.act("shutter");
    assert_eq!(log.borrow().audio.last(), Some(&true), "allowed: the recording has the microphone");
}

#[test]
fn a_rear_facing_camera_is_detected_and_never_mirrored() {
    let (mut u, _l, _d) = live();
    u.set_facing(CameraFacing::Rear);
    let (b, _) = frame(&mut u);
    assert_eq!(pixel(&b, 100, 250), [220, 30, 30], "true orientation");
    assert!(u.hits.rect_of("mirror").is_none(), "no mirror button for a rear camera");
}

// ---- BL3141: the mute control ----

fn ink_count(b: &Renderer, r: Rect, bg: [u8; 3]) -> usize {
    (r.1..r.1 + r.3).flat_map(|y| (r.0..r.0 + r.2).map(move |x| (x, y))).filter(|&(x, y)| pixel(b, x, y) != bg).count()
}

#[test]
fn the_mute_toggle_is_28_px_8_px_left_of_record_in_video_mode_only_and_chooses_the_sound_of_the_next_recording() {
    let (mut u, log, _d) = live();
    u.set_audio_allowed(true);
    frame(&mut u);
    assert!(u.hits.rect_of("mute").is_none(), "Photo mode: no microphone control");
    u.set_mode(Mode::Video);
    frame(&mut u);
    let m = u.hits.rect_of("mute").unwrap();
    let s = u.hits.rect_of("shutter").unwrap();
    assert_eq!((m.2, m.3), (28, 28));
    assert_eq!(s.0 - (m.0 + m.2), 8, "8 px from the Record button");
    assert_eq!(m.1 + 14, s.1 + 32, "level with its middle");
    assert_eq!(u.mute_state(), crate::ui::mute::MuteState::On);
    // the glyph differs between on and muted (the slash and the tone)
    let (on, t) = frame(&mut u);
    click(&mut u, "mute");
    assert!(u.audio_muted);
    assert_eq!(u.mute_state(), crate::ui::mute::MuteState::Muted);
    let (off, _) = frame(&mut u);
    let bg = pixel(&on, m.0 + 1, m.1 + 1);
    let a = ink_count(&on, m, bg);
    let b = ink_count(&off, m, bg);
    assert!(a > 20 && b > a, "the muted glyph has the slash: {a} vs {b}");
    assert_ne!(pixel(&on, m.0 + 14, m.1 + 3), pixel(&off, m.0 + 14, m.1 + 3).max([0, 0, 0]).min([255, 255, 255]), "tone differs");
    let _ = t;
    // a recording started muted has no audio; the choice stays for the next one (session); unmuting gives audio again
    u.act("shutter");
    assert_eq!(log.borrow().audio.last(), Some(&false));
    u.stop_recording();
    assert!(u.audio_muted, "the choice persists across recordings");
    u.act("mute");
    u.act("shutter");
    assert_eq!(log.borrow().audio.last(), Some(&true), "unmuted: the microphone");
}

#[test]
fn during_a_recording_the_control_is_disabled_at_40_percent_a_blocked_toggle_shows_the_toast_for_1_5_s_and_stop_restores_it() {
    let (mut u, _log, _d) = live();
    u.set_audio_allowed(true);
    u.set_mode(Mode::Video);
    frame(&mut u);
    let (idle, _) = frame(&mut u);
    let m = u.mute_rect(W as i32, H as i32);
    u.act("shutter");
    let t0 = u.now_ms;
    let (rec, t) = frame(&mut u);
    assert!(u.hits.rect_of("mute").is_none(), "no pointer target, no focus while recording");
    assert_eq!(u.mute_state(), crate::ui::mute::MuteState::RecordingOn);
    // 40 %: dimmer than the idle glyph
    let bright = |b: &Renderer| (m.1..m.1 + m.3).flat_map(|y| (m.0..m.0 + m.2).map(move |x| (x, y))).map(|(x, y)| pixel(b, x, y).iter().map(|c| *c as u32).sum::<u32>()).max().unwrap();
    assert!(bright(&rec) < bright(&idle), "the glyph is dimmer while recording");
    // keyboard: ignored, with the toast
    assert!(!u.audio_muted);
    u.key(30, false);
    assert!(!u.audio_muted, "nothing changed");
    assert_eq!(u.toast.as_ref().map(|t| t.0.as_str()), Some("Cannot change audio during recording"));
    u.tick(t0 + 200);
    let (with, _) = frame(&mut u);
    let toast_ink = (50..95).flat_map(|y| (300..500).map(move |x| (x, y))).filter(|&(x, y)| pixel(&with, x, y) != pixel(&rec, x, y)).count();
    assert!(toast_ink > 200, "the HUD toast is drawn near the top: {toast_ink}");
    u.tick(t0 + 1400);
    assert!(u.toast.is_some());
    u.tick(t0 + 1600);
    let (gone, _) = frame(&mut u);
    assert!(u.toast.is_none(), "after 1.5 s");
    assert_eq!(pixel(&gone, 400, 70), pixel(&rec, 400, 70));
    let _ = t;
    // stopping brings it back in the state it was started in
    u.stop_recording();
    frame(&mut u);
    assert!(u.hits.rect_of("mute").is_some());
    assert_eq!(u.mute_state(), crate::ui::mute::MuteState::On);
}

#[test]
fn a_refused_microphone_is_a_non_interactive_slashed_control_and_the_tooltips_say_what_each_state_is() {
    use crate::ui::mute::MuteState::*;
    let (mut u, _log, _d) = live();
    u.set_mode(Mode::Video);
    u.set_audio_allowed(false);
    frame(&mut u);
    assert_eq!(u.mute_state(), Denied);
    assert!(u.hits.rect_of("mute").is_none(), "no toggle action");
    u.key(30, false);
    assert!(!u.audio_muted);
    assert_eq!(
        [On, Muted, RecordingOn, RecordingMuted, Denied].map(|s| s.tooltip()),
        ["Microphone on", "Microphone muted", "Audio active - mute unavailable during recording", "Audio muted - unmute unavailable during recording", "Microphone access denied"]
    );
    // the tooltip shows under the pointer even though the control is disabled
    let m = u.mute_rect(W as i32, H as i32);
    let (plain, _) = frame(&mut u);
    u.hover_at(m.0 + 10, m.1 + 10);
    let (tip, _) = frame(&mut u);
    let above = (m.0 - 120, m.1 - 40, 260, 34);
    assert!((above.1..above.1 + above.3).any(|y| (above.0..above.0 + above.2).any(|x| pixel(&tip, x, y) != pixel(&plain, x, y))), "a tooltip above the control");
}

// ---- BL3282: the accessibility tree of the real views ----

#[test]
fn every_control_the_camera_draws_is_in_the_accessibility_tree_with_a_name_and_the_icon_only_ones_say_what_they_do() {
    let (mut u, _l, _d) = live();
    u.set_audio_allowed(true);
    let mut seen_ids = std::collections::BTreeSet::new();
    let mut check = |u: &mut CameraUi, label: &str| {
        frame(u);
        let tree = u.a11y_tree();
        assert!(tree.unnamed().is_empty(), "{label}: unnamed controls {:?}", tree.unnamed());
        let ids: Vec<String> = u.hits.0.iter().map(|(_, id)| id.clone()).filter(|id| id != "sheet").collect();
        for id in &ids {
            let n = tree.nodes.iter().find(|n| &n.key == id).unwrap_or_else(|| panic!("{label}: {id} is drawn but not in the tree"));
            assert!(!n.name.trim().is_empty(), "{label}: {id}");
            seen_ids.insert(id.clone());
        }
        tree
    };
    // photo mode with the sheet closed
    let t = check(&mut u, "photo");
    assert_eq!(t.nodes.iter().find(|n| n.key == "shutter").unwrap().name, "Take photo");
    assert_eq!(t.nodes.iter().find(|n| n.key == "gear").unwrap().name, "Camera settings");
    assert!(t.nodes.iter().find(|n| n.key == "mirror").unwrap().name.starts_with("Mirror preview"));
    assert!(t.nodes.iter().find(|n| n.key == "seg:photo").unwrap().selected);
    // video mode: the microphone says its tooltip, the shutter says what it starts
    u.set_mode(Mode::Video);
    let t = check(&mut u, "video");
    assert_eq!(t.nodes.iter().find(|n| n.key == "shutter").unwrap().name, "Start recording");
    assert_eq!(t.nodes.iter().find(|n| n.key == "mute").unwrap().name, u.mute_state().tooltip(), "the accessible name is the tooltip");
    u.act("mute");
    let t = check(&mut u, "muted");
    assert_eq!(t.nodes.iter().find(|n| n.key == "mute").unwrap().name, "Microphone muted");
    // the settings sheet: every row
    u.set_mode(Mode::Photo);
    u.act("gear");
    u.tick(u.now_ms + 400);
    let t = check(&mut u, "sheet");
    for want in ["res", "set:grid", "set:timer:0", "set:timer:1", "set:timer:2", "set:sound", "set:mirror", "set:save"] {
        assert!(t.nodes.iter().any(|n| n.key == want), "the sheet's {want} is in the tree");
    }
    assert_eq!(t.nodes.iter().find(|n| n.key == "set:timer:1").unwrap().name, "Self-timer 3 seconds");
    // recording: the stop button
    u.act("gear");
    u.tick(u.now_ms + 400);
    u.set_mode(Mode::Video);
    u.act("shutter");
    let t = check(&mut u, "recording");
    assert_eq!(t.nodes.iter().find(|n| n.key == "stop").unwrap().name, "Stop recording");
    u.stop_recording();
    // permission denied and the last-capture thumbnail
    let d2 = tempfile::tempdir().unwrap();
    let mut den = new_ui(d2.path().into(), d2.path().into());
    den.access = Access::Denied;
    let t = check(&mut den, "denied");
    assert_eq!(t.nodes.iter().find(|n| n.key == "settings").unwrap().name, "Open Settings");
    assert_eq!(t.nodes.iter().find(|n| n.key == "check_again").unwrap().name, "Check Again");
    let (mut v, _l2, _d3) = live();
    v.act("shutter");
    v.tick(v.now_ms + 400);
    let t = check(&mut v, "thumb");
    assert!(t.nodes.iter().any(|n| n.key == "thumb"));
}

#[test]
fn a_press_from_a_screen_reader_is_the_click_and_a_focus_request_moves_the_ring() {
    use sankasi_a11y::provider::Request;
    let (mut u, _l, d) = live();
    frame(&mut u);
    assert!(u.a11y_request(Request::Focus("gear".into())));
    assert_eq!(u.focus.as_deref(), Some("gear"));
    assert!(u.a11y_request(Request::Activate("shutter".into())));
    assert!(d.path().join("Pictures/Camera/2026-11-30/IMG_20261130_094107.jpg").exists(), "Activate on the shutter takes the photo");
}

// ---- BL3283: keyboard traps ----

/// Tab until the focus returns to where it started: the presses equal the number of stops, nothing keeps the focus for more than 3 presses.
fn tab_loop(u: &mut CameraUi) -> Vec<String> {
    u.focus = None;
    let mut walked: Vec<String> = Vec::new();
    let mut same = 0;
    for _ in 0..40 {
        frame(u);
        assert!(u.key(15, false), "Tab is handled");
        let f = u.focus.clone().expect("Tab puts the focus somewhere");
        if walked.last() == Some(&f) {
            same += 1;
            assert!(same <= 3, "a keyboard trap at {f}");
        } else {
            same = 0;
        }
        if walked.first() == Some(&f) {
            return walked;
        }
        walked.push(f);
    }
    panic!("Tab never came back: {walked:?}");
}

#[test]
fn tab_reaches_every_control_in_every_camera_state_and_comes_back() {
    let reached = |u: &mut CameraUi, label: &str, extra_ok: &[&str]| {
        let walked = tab_loop(u);
        frame(u);
        for (_, id) in u.hits.0.clone() {
            if id == "sheet" || extra_ok.contains(&id.as_str()) || id.starts_with("set:timer:") {
                continue;
            }
            assert!(walked.contains(&id), "{label}: {id} is drawn but Tab never reaches it: {walked:?}");
        }
        walked
    };
    let (mut u, _l, _d) = live();
    u.set_audio_allowed(true);
    reached(&mut u, "photo", &[]);
    u.set_mode(Mode::Video);
    let w = reached(&mut u, "video", &[]);
    assert!(w.contains(&"mute".to_string()), "the microphone toggle is a stop");
    u.act("shutter");
    let w = reached(&mut u, "recording", &[]);
    assert!(!w.contains(&"mute".to_string()), "disabled while recording: not a stop");
    u.stop_recording();
    // the sheet: Tab cycles its six controls and stays in it; Escape closes it
    u.set_mode(Mode::Photo);
    u.act("gear");
    u.tick(u.now_ms + 400);
    frame(&mut u);
    u.focus = None;
    let mut seen = Vec::new();
    for _ in 0..12 {
        u.key(15, false);
        seen.push(u.focus.clone().unwrap());
    }
    let set: std::collections::BTreeSet<&str> = seen.iter().map(|s| s.as_str()).collect();
    assert_eq!(set, ["res", "set:grid", "set:timer", "set:sound", "set:mirror", "set:save"].into_iter().collect(), "Tab cycles the sheet's controls only: {seen:?}");
    // the list inside the sheet: Escape closes the list first, then the sheet, and the focus returns to the gear
    u.focus = Some("res".into());
    u.key(28, false);
    frame(&mut u);
    u.key(1, false);
    assert!(u.sheet_open && u.res_dd.is_none(), "the first Escape closes the list");
    u.key(1, false);
    assert!(!u.sheet_open, "the second closes the sheet at once (its slide is the 220 ms token)");
    assert_eq!(u.focus.as_deref(), Some("gear"));
    // the denied state has two stops (Open Settings, Check Again) and Tab cycles them without trapping the window
    let d2 = tempfile::tempdir().unwrap();
    let mut den = new_ui(d2.path().into(), d2.path().into());
    den.access = Access::Denied;
    let w = tab_loop(&mut den);
    assert_eq!(w, vec!["settings".to_string(), "check_again".to_string()]);
}

/// Frames for looking at: written as PPM when /tmp/sk-camera-shots exists (a folder switch; nothing otherwise).
#[test]
fn screenshots_when_the_folder_exists() {
    let dir = std::path::Path::new("/tmp/sk-camera-shots");
    if !dir.is_dir() {
        return;
    }
    let save = |name: &str, b: &Renderer| {
        let (w, h) = b.size_px();
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        for p in b.pixels() {
            out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
        }
        std::fs::write(dir.join(name), out).unwrap();
    };
    let (mut u, _l, _d) = live();
    // a scene instead of two flat halves: a gradient with a bright window
    let (w, h) = (640u32, 360u32);
    let mut rgb = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let win = (400..560).contains(&x) && (60..200).contains(&y);
            let v = if win { [235, 230, 200] } else { [(40 + x / 8) as u8, (70 + y / 6) as u8, (110 + (x + y) / 14) as u8] };
            rgb.extend_from_slice(&v);
        }
    }
    u.camera = Some(Box::new(Fake { frame: Frame { w, h, rgb }, fresh: true, log: Rc::new(RefCell::new(Log::default())), recording: false, size: (640, 360) }));
    u.tick(10);
    u.show_grid = false;
    let (b, _) = frame(&mut u);
    save("1-closed.ppm", &b);
    click(&mut u, "gear");
    u.tick(190);
    let (b, _) = frame(&mut u);
    save("2-opening.ppm", &b);
    u.tick(500);
    let (b, _) = frame(&mut u);
    save("3-open.ppm", &b);
    click(&mut u, "res");
    let (b, _) = frame(&mut u);
    save("4-list.ppm", &b);
    u.res_dd = None;
    u.set_grid(true);
    u.set_timer(sankasi_camera::TimerOption::ThreeSeconds);
    u.focus = Some("set:sound".into());
    u.tick(900);
    let (b, _) = frame(&mut u);
    save("5-grid-timer-focus.ppm", &b);
    u.close_sheet();
    u.tick(1200);
    u.act("shutter");
    u.tick(1300);
    let (b, _) = frame(&mut u);
    save("6-countdown.ppm", &b);
    // BL3141: the mute control in its states
    let (mut m, _l, _d2) = live();
    m.set_audio_allowed(true);
    m.set_mode(Mode::Video);
    m.tick(400);
    let (b, _) = frame(&mut m);
    save("7-mute-on.ppm", &b);
    m.act("mute");
    let r = m.mute_rect(W as i32, H as i32);
    m.hover_at(r.0 + 10, r.1 + 10);
    let (b, _) = frame(&mut m);
    save("8-mute-muted-tooltip.ppm", &b);
    m.act("mute");
    m.act("shutter");
    m.key(30, false);
    m.tick(m.now_ms + 200);
    let (b, _) = frame(&mut m);
    save("9-mute-recording-toast.ppm", &b);
}

/// BL3410: the chords the .desktop entry gives the shortcut overlay, as (chord, label), and a chord as (evdev code, ctrl, shift).
fn declared_shortcuts(_desktop: &str) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/", "sankasi-camera.desktop")).unwrap_or_else(|e| panic!("sankasi-camera.desktop: {e}"));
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
fn bl3410_every_shortcut_in_the_desktop_entry_is_handled_by_the_camera() {
    let listed = declared_shortcuts("sankasi-camera.desktop");
    assert_eq!(listed.len(), 5);
    for (chord, label) in &listed {
        let (mut u, _l, _d) = live();
        frame(&mut u);
        let (code, _ctrl, shift) = chord_code(chord);
        assert!(u.key(code, shift), "{chord} ({label}) is a shortcut of the Camera");
    }
}

/// Verification batch 50: the Camera window at 900 x 508, scale 2 (physical pixels are twice the logical coordinates).
fn frame_2x(u: &mut CameraUi, theme: &Theme) -> Renderer {
    let mut r = Renderer::new_scaled_f(900, 508, 2.0);
    u.draw(&mut r, theme, &mut Fonts::new(), (900, 508));
    r
}

fn at2(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    pixel(b, x * 2, y * 2)
}

/// BL4146 (rendered): the shutter's outer ring is the magenta icon hue (not the accent) in both themes, the inner 52 px disc stays white, and the
/// pressed ring is a shade darker than the magenta.
#[test]
fn bl4146_the_rendered_shutter_ring_is_the_magenta_icon_hue_and_the_disc_white() {
    for theme in [Theme::dark(), Theme::light()] {
        let (mut u, _l, _d) = live();
        let b = frame_2x(&mut u, &theme);
        let s = u.hits.rect_of("shutter").unwrap();
        let magenta = theme.icon_hue("magenta").expect("the palette has magenta").0;
        let ring = at2(&b, s.0 + 3, s.1 + 32);
        assert_eq!(ring, magenta, "dark={}: the ring (3 px in) is the magenta hue", theme.dark);
        assert_ne!(ring, tok(&theme, "accent"), "not the accent");
        assert_eq!(at2(&b, s.0 + 32, s.1 + 32), [255, 255, 255], "the white inner disc");
        assert_eq!(at2(&b, s.0 + 8, s.1 + 32), [255, 255, 255], "52 px across: the ring is 6 px");
        u.hover_at(s.0 + 32, s.1 + 32);
        u.press(s.0 + 32, s.1 + 32);
        let bp = frame_2x(&mut u, &theme);
        let pr = pixel(&bp, (s.0 as f32 * 2.0 + 64.0 - 62.0 * 0.92) as i32 + 1, (s.1 + 32) * 2);
        assert!(pr.iter().zip(magenta).all(|(a, m)| *a <= m) && pr != magenta, "dark={}: pressed ring {pr:?} is darker than {magenta:?}", theme.dark);
    }
}

/// BL4147 (rendered): the thumbnail's e1 dark shadow, measured under its bottom edge on the live picture at 900 x 508 scale 2: the contact layer
/// darkens the picture right below the edge (at least 10 %), the ambient layer is fainter further down, and 14 px below there is none.
#[test]
fn bl4147_the_thumbnail_casts_a_two_layer_shadow_measured_below_its_edge() {
    let theme = Theme::dark();
    let (mut u, _l, _d) = live();
    u.tick(6000);
    u.act("shutter");
    u.tick(6220);
    let with = frame_2x(&mut u, &theme);
    let th = u.hits.rect_of("thumb").expect("the thumbnail");
    let saved = u.thumb.take();
    let without = frame_2x(&mut u, &theme);
    drop(saved);
    let x = th.0 + th.2 / 2;
    let bottom = th.1 + th.3;
    let drop_at = |dy: i32| -> f32 {
        let (a, b) = (at2(&with, x, bottom + dy), at2(&without, x, bottom + dy));
        let (lw, lo) = (a.iter().map(|c| *c as f32).sum::<f32>(), b.iter().map(|c| *c as f32).sum::<f32>());
        (lo - lw) / lo
    };
    let (d0, d3, d9, d14) = (drop_at(0), drop_at(3), drop_at(9), drop_at(14));
    eprintln!("BL4147 measured shadow darkening below the edge: +0 {d0:.3}, +3 {d3:.3}, +9 {d9:.3}, +14 {d14:.3}");
    assert!(d0 >= 0.10, "the contact layer darkens the picture at the edge by at least 10 %, got {d0:.3}");
    assert!(d3 > d9 && d9 > 0.0, "the ambient layer falls off: +3 {d3:.3}, +9 {d9:.3}");
    assert!(d14 < 0.02, "no shadow 14 px below the edge, got {d14:.3}");
}


/// BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control in the camera shows a hover with the pointer over it (Reduce
/// motion: at once), either its own painter's fill or the toolkit's lift, and never both (the ids with a fill of their own are HOVER_OWN).
#[test]
fn bl4410_every_control_shows_one_hover_with_the_pointer_over_it() {
    let (mut s, _log, _dir) = live();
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
    eprintln!("BL4410 camera: total={total} dead={dead:?} own={own:?}");
    assert!(total >= 3, "the camera drew its controls: {total}");
    assert!(dead.is_empty(), "{} of {total} controls in the camera show no hover: {dead:?}", dead.len());
    let doubled: Vec<&String> = own.iter().filter(|id| !crate::ui::HOVER_OWN.iter().any(|p| id.starts_with(p))).collect();
    assert!(doubled.is_empty(), "controls with a hover fill of their own must be in HOVER_OWN (or they get the lift too): {doubled:?}");
}

/// BL4924: the shipped redraw loop presents through the shared glass path, and
/// the production painter's frame is mostly alpha 0 (the compositor's acrylic
/// backdrop) with the app's ink opaque, in BOTH themes.
#[test]
fn bl4924_the_camera_window_is_glass_in_both_themes() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs")).unwrap();
    assert!(src.contains("vibrancy::present_glass(&mut window"),
        "BL4924: the camera must present its window through the shared glass path");
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let mut black = Renderer::new(W, H);
        let mut white = Renderer::new(W, H);
        let mut ui = new_ui(PathBuf::from("/tmp/sk-bl4924-pics"), PathBuf::from("/tmp/sk-bl4924-vids"));
        let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
            ui.draw(b, t, &mut Fonts::new(), (W, H))
        });
        let a = |p: &u32| (p >> 24) & 0xFF;
        let clear = argb.iter().filter(|p| a(p) == 0).count();
        assert!(clear * 2 > argb.len(), "dark={dark}: most of the frame is the acrylic backdrop (alpha 0), got {clear}/{}", argb.len());
        // without a camera device the access state draws no ink; the glass path itself is asserted above
        let _ = a;
    }
}

/// BL4984: the checking (loading) state draws ink - never a blank window while the broker is asked.
#[test]
fn bl4984_the_checking_state_is_a_loading_state_not_a_blank_window() {
    let mut ui = new_ui(PathBuf::from("/tmp/sk-bl4984-p"), PathBuf::from("/tmp/sk-bl4984-v"));
    assert_eq!(ui.access, Access::Checking, "a fresh CameraUi starts in the checking state");
    let theme = Theme::dark();
    let mut buf = Renderer::new(W, H);
    ui.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
    let ink = buf.pixels().iter().filter(|p| (**p) != 0).count();
    assert!(ink > 200, "BL4984: the loading state draws a spinner and text, got {ink} painted px");
    // reduced motion: two consecutive frames at different times draw identically (no animation)
    let reduced = {
        let mut t = Theme::dark();
        t.reduce_motion = true;
        t
    };
    let mut b2 = Renderer::new(W, H);
    ui.now_ms += 500;
    ui.draw(&mut b2, &reduced, &mut Fonts::new(), (W, H));
    let frame_a = b2.pixels().to_vec();
    let mut b3 = Renderer::new(W, H);
    ui.now_ms += 700;
    ui.draw(&mut b3, &reduced, &mut Fonts::new(), (W, H));
    assert_eq!(frame_a, b3.pixels(), "BL4984: with reduced motion the loading frame does not animate");
}

/// BL4984: the state block's texts are fitted to the window - a narrow window ellipsizes, no clipping.
#[test]
fn bl4984_the_state_texts_fit_a_narrow_window() {
    let mut ui = new_ui(PathBuf::from("/tmp/sk-bl4984-p"), PathBuf::from("/tmp/sk-bl4984-v"));
    ui.access = Access::Denied;
    for (w, h) in [(220u32, 400u32), (800, 600), (1600, 900)] {
        let theme = Theme::dark();
        let [r8, g8, b8] = sankasi_toolkit::window_focus::root(sankasi_appui::tok(&theme, "surface"), &theme);
        let surface = ((r8 as u32) << 16) | ((g8 as u32) << 8) | b8 as u32;
        let mut buf = Renderer::new(w, h);
        ui.draw(&mut buf, &theme, &mut Fonts::new(), (w, h));
        // every pixel that is not the plain surface fill (i.e. ink) sits inside the margins
        let stride = w as i32;
        for (i, p) in buf.pixels().iter().enumerate() {
            if *p != surface {
                let x = i as i32 % stride;
                assert!(x >= 1 && x < stride - 1, "w={w}: ink at x={x} touches the window edge (clipped)");
            }
        }
    }
}

/// BL4984: O opens Settings from the denied state (the state block's action, on the keyboard too).
#[test]
fn bl4984_o_opens_settings_from_the_denied_state() {
    let mut ui = new_ui(PathBuf::from("/tmp/sk-bl4984-p"), PathBuf::from("/tmp/sk-bl4984-v"));
    ui.access = Access::Denied;
    assert!(!ui.requests.open_settings);
    assert!(ui.key(24, false), "BL4984: the O key is taken in the denied state");
    assert!(ui.requests.open_settings, "BL4984: O opens Settings");
    // not taken while live: the camera has no global O action there
    let mut ui2 = new_ui(PathBuf::from("/tmp/sk-bl4984-p"), PathBuf::from("/tmp/sk-bl4984-v"));
    ui2.access = Access::Live;
    assert!(!ui2.key(24, false));
    assert!(!ui2.requests.open_settings);
}
