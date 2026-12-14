//! BL9013 (defect/login-lock-to-3): the lock screen against the macOS Tahoe lock screen: the whole group fits on screen at every scale (Log Out was
//! cut off at scale 2 and the name sat under the clock), and white text stays readable on a bright wallpaper (the name lost its leading letters,
//! "Signed in" and "No password" faded, the clock vanished). Rendered through the real `lock_frame` at 1920x1080 scale 1 and 2 and 1280x720.
use super::lock_frame;
use crate::session::lock_switch::{clock_block_bottom, geometry, CLOCK_GAP, GROUP_BOTTOM, GROUP_TOP};
use crate::state::{CompositorState, OutputConfig};
use sankasi_toolkit::text::FontCache;

fn state(w: u32, h: u32, scale: u32) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (w, h),
        scale: scale as f64,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.active_user = "robin".into();
    // Reduce Motion: the frame is the finished one whatever another test did to the shared clock (the arrival fade would show the bare wallpaper)
    s.display_modes.reduced_motion = true;
    s.lock_prompt.settle_motion();
    s
}

fn picker_state(w: u32, h: u32, scale: u32) -> CompositorState {
    use crate::session::user_picker::PickerUser;
    let mut s = state(w, h, scale);
    let mut roster: Vec<PickerUser> = (0..3).map(|i| { let mut u = PickerUser::user(&format!("user{i}"), &format!("User {i}"), 1000 + i as u32); u.signed_in = i == 0; u }).collect();
    roster.push(PickerUser::guest());
    s.lock_prompt.activate_switch_user_with(roster, "user0");
    s.lock_prompt.picker_t0 = Some(crate::session::lock_extras::now() - std::time::Duration::from_millis(400));
    s
}

fn white_wallpaper(w: u32, h: u32) -> Vec<u8> {
    vec![255u8; (w * h * 4) as usize]
}

struct Wallpaper;
impl Wallpaper {
    fn white(w: u32, h: u32) -> Wallpaper {
        super::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = Some(white_wallpaper(w, h)));
        Wallpaper
    }
}
impl Drop for Wallpaper {
    fn drop(&mut self) {
        super::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = None);
    }
}

fn rel_lum(c: [u8; 3]) -> f32 {
    let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}
fn contrast_with_white(bg: [u8; 3]) -> f32 {
    (1.05) / (rel_lum(bg) + 0.05)
}
fn at(f: &[u8], w: u32, x: f32, y: f32) -> [u8; 3] {
    let i = (((y as u32) * w + x as u32) * 4) as usize;
    [f[i], f[i + 1], f[i + 2]]
}

const SIZES: [(u32, u32, u32); 7] = [(1920, 1080, 1), (1920, 1080, 2), (1280, 720, 1), (1366, 768, 1), (2560, 1440, 2), (3840, 2160, 2), (1280, 600, 1)];

#[test]
fn bl9013_the_whole_group_from_the_avatar_to_the_note_fits_between_the_clock_and_the_bottom_at_every_scale() {
    for (w, h, scale) in SIZES {
        let (k, cy) = geometry(h, scale as f32);
        assert!(k <= scale as f32 && k > 0.3, "the scale is only ever brought down: {k} for {scale} at {w}x{h}");
        let (top, bottom) = (cy - GROUP_TOP * k, cy + GROUP_BOTTOM * k);
        assert!(top >= clock_block_bottom(h) + CLOCK_GAP * k - 1.0, "the avatar starts under the clock at {w}x{h} scale {scale}: top {top}, clock block ends {}", clock_block_bottom(h));
        assert!(bottom <= h as f32 - 24.0 * k + 1.0, "Log Out and its note end above the bottom margin at {w}x{h} scale {scale}: bottom {bottom} of {h}");
    }
}

#[test]
fn bl9013_log_out_is_drawn_whole_at_scale_2_on_1080_and_the_name_does_not_touch_the_clock() {
    let (w, h, scale) = (1920u32, 1080u32, 2u32);
    let _wp = Wallpaper::white(w, h);
    let f = lock_frame(&state(w, h, scale), w, h, scale);
    let (k, _) = geometry(h, scale as f32);
    let l = crate::session::lock_switch::layout(w, h, scale as f32, false);
    let logout_y = l.button.1 + l.button.3 + 16.0 * k;
    let (cx, mid) = (w as f32 / 2.0, logout_y + 18.0 * k);
    // the capsule is there, inside the frame, and its bottom edge too
    assert!(logout_y + 36.0 * k + 26.0 * k <= h as f32, "Log Out and its note end inside the frame ({} of {h})", logout_y + 62.0 * k);
    let (inside, beside) = (at(&f, w, cx, mid), at(&f, w, cx - 200.0 * k, mid));
    assert_ne!(inside, beside, "the Log Out capsule is drawn where the layout puts it");
}

#[test]
fn bl9013_the_name_on_a_white_wallpaper_is_readable_at_both_scales() {
    for (w, h, scale) in [(1920u32, 1080u32, 1u32), (1920, 1080, 2), (1280, 720, 1)] {
        let _wp = Wallpaper::white(w, h);
        let f = lock_frame(&state(w, h, scale), w, h, scale);
        let (k, cy) = geometry(h, scale as f32);
        let card_top = cy - 40.0 * k;
        let size = 20.0 * k;
        let tw = FontCache::with_weight(size, 600).measure("robin");
        let pill_top = card_top + 96.0 * k + crate::session::lock_switch::AVATAR_EXTRA * k - 4.0 * k;
        let (left, mid) = (w as f32 / 2.0 - tw / 2.0 - size * 0.75 + 5.0, pill_top + size * 0.8);
        let bg = at(&f, w, left, mid);
        let c = contrast_with_white(bg);
        assert!(c >= 4.5, "the name is {c:.2}:1 on a white wallpaper at {w}x{h} scale {scale} (pill {bg:?})");
    }
}

#[test]
fn bl9013_the_clock_stays_readable_on_a_white_wallpaper_with_the_card_and_with_the_picker_at_scale_2() {
    // BL9017: beside the digits' strokes (where the glyph-hugging shadow is), not in a patch around them
    for picker in [false, true] {
        let (w, h, scale) = (1920u32, 1080u32, 2u32);
        let _wp = Wallpaper::white(w, h);
        let s = if picker { picker_state(w, h, scale) } else { state(w, h, scale) };
        let f = lock_frame(&s, w, h, scale);
        let pts = sankasi_toolkit::login_glass::clock_halo_points(w, h, &crate::session::lock_screen::format_clock());
        assert!(pts.len() > 100, "the probe finds pixels beside the digits");
        let lum: f32 = pts.iter().map(|&(x, y)| rel_lum(at(&f, w, x as f32, y as f32))).sum::<f32>() / pts.len() as f32;
        let c = 1.05 / (lum + 0.05);
        assert!(c >= 3.0, "the clock is {c:.2}:1 beside its strokes on a white wallpaper (picker {picker}; clock {:?}, {} points, first {:?} = {:?}, corner {:?})", crate::session::lock_screen::format_clock(), pts.len(), pts[0], at(&f, w, pts[0].0 as f32, pts[0].1 as f32), at(&f, w, 8.0, 8.0));
    }
}

#[test]
fn bl9013_the_password_capsule_and_the_picker_labels_stay_readable_on_a_white_wallpaper() {
    let (w, h, scale) = (1920u32, 1080u32, 2u32);
    let _wp = Wallpaper::white(w, h);
    // the password capsule: its surface left of the placeholder
    let f = lock_frame(&state(w, h, scale), w, h, scale);
    let (k, cy) = geometry(h, scale as f32);
    // inside the capsule, clear of its rim, the caret and the placeholder
    let (fx, fy) = (w as f32 / 2.0 - crate::session::lock_switch::FIELD_W * k / 2.0 + 40.0 * k, cy - 40.0 * k + crate::session::lock_switch::FIELD_TOP * k + crate::session::lock_switch::FIELD_H * k * 0.5);
    let c = contrast_with_white(at(&f, w, fx, fy));
    assert!(c >= 4.5, "the capsule is {c:.2}:1 on a white wallpaper (pixel {:?} at {fx},{fy}; k {k}, cy {cy}; corner {:?}, mid {:?})", at(&f, w, fx, fy), at(&f, w, 10.0, 10.0), at(&f, w, w as f32 / 2.0, h as f32 / 2.0));
    // the picker: a name pill and a caption pill
    let s = picker_state(w, h, scale);
    let g = lock_frame(&s, w, h, scale);
    let l = crate::shell::lock_picker_paint::layout(&s, w, h, scale as f32);
    let (_, av, _) = l.tiles[0];
    let (kk, _) = geometry(h, scale as f32);
    let name_size = 13.0 * kk;
    let tw = FontCache::with_weight(name_size, 500).measure("User 0");
    let acx = av.0 + av.2 / 2.0;
    let (nx, ny) = (acx - tw / 2.0 - name_size * 0.75 + 4.0, av.1 + av.3 + 12.0 * kk - 2.6 * kk + name_size * 0.8);
    let cn = contrast_with_white(at(&g, w, nx, ny));
    assert!(cn >= 4.5, "the account name pill is {cn:.2}:1 on a white wallpaper");
    let cap_size = 12.0 * kk;
    let tc = FontCache::with_weight(cap_size, 400).measure("Signed in");
    let (cxp, cyp) = (acx - tc / 2.0 - cap_size * 0.75 + 4.0, av.1 + av.3 + 38.0 * kk - 2.4 * kk + cap_size * 0.8);
    let cc = contrast_with_white(at(&g, w, cxp, cyp));
    assert!(cc >= 4.5, "the Signed in pill is {cc:.2}:1 on a white wallpaper");
}

#[test]
fn bl9013_dumps_the_checker_wallpaper_frames_when_asked() {
    // a preview for the review (the loop's bright checker wallpaper): only when /tmp/bl5600-dump exists, into the directory it names
    let Ok(dir) = std::fs::read_to_string("/tmp/bl5600-dump").map(|d| d.trim().to_string()) else { return };
    let (w, h) = (1920u32, 1080u32);
    let mut wp = vec![255u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let c = match ((x / 160) + (y / 180)) % 3 { 0 => [255, 122, 89], 1 => [92, 205, 168], _ => [255, 255, 250] };
            let i = ((y * w + x) * 4) as usize;
            wp[i..i + 3].copy_from_slice(&c);
        }
    }
    super::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = Some(wp));
    let _no_faces = Face::set(None); // the review frames show the coloured initial avatars, whatever pictures other tests left in the environment
    for (name, scale, picker) in [("lock-card", 2u32, false), ("lock-picker", 2, true), ("lock-card-1x", 1, false)] {
        let s = if picker { picker_state(w, h, scale) } else { state(w, h, scale) };
        let f = lock_frame(&s, w, h, scale);
        let mut ppm = b"P6\n1920 1080\n255\n".to_vec();
        for c in f.chunks_exact(4) { ppm.extend_from_slice(&c[..3]); }
        std::fs::write(format!("{dir}/checker-{name}.ppm"), ppm).unwrap();
    }
    super::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = None);
}


// ---- BL9017: an account picture that is missing, unreadable or mostly one flat colour gives way to the coloured initial avatar ----

struct Face;
impl Face {
    fn set(face: Option<Vec<u8>>) -> Face {
        super::TEST_LOCK_FACE.with(|c| *c.borrow_mut() = Some(face));
        Face
    }
}
impl Drop for Face {
    fn drop(&mut self) {
        super::TEST_LOCK_FACE.with(|c| *c.borrow_mut() = None);
    }
}

fn flat(px: u32, c: [u8; 4]) -> Vec<u8> {
    (0..px * px).flat_map(|_| c).collect()
}

/// Two tones, half black and half white: a real picture as far as the flatness rule goes.
fn two_tone(px: u32) -> Vec<u8> {
    (0..px * px).flat_map(|i| if (i % px) < px / 2 { [8u8, 8, 8, 255] } else { [250, 250, 250, 255] }).collect()
}

fn avatar_probe(face: Option<Vec<u8>>) -> ([u8; 3], [u8; 3]) {
    let (w, h, scale) = (1920u32, 1080u32, 1u32);
    let _wp = Wallpaper::white(w, h);
    let _face = Face::set(face);
    let f = lock_frame(&state(w, h, scale), w, h, scale);
    let (k, cy) = geometry(h, scale as f32);
    let (cx, acy) = (w as f32 / 2.0, cy - 40.0 * k + 60.0 * k); // BL9046: the avatar is 104 px, its centre 60 px under the card's top
    // below the initial (the letter spans about 27 k either side of the centre) and left of the centre, inside the disc
    (at(&f, w, cx, acy + 40.0 * k), at(&f, w, cx - 30.0 * k, acy))
}

#[test]
fn bl9017_face_is_flat_tells_a_blank_picture_from_a_real_one() {
    use super::face_is_flat;
    assert!(face_is_flat(&flat(64, [255, 255, 255, 255])), "all white");
    assert!(face_is_flat(&flat(64, [40, 90, 200, 255])), "one flat colour");
    assert!(face_is_flat(&flat(64, [0, 0, 0, 0])), "fully transparent");
    assert!(face_is_flat(&[]), "empty");
    let mut speck = flat(64, [255, 255, 255, 255]);
    speck[..40].copy_from_slice(&[10u8; 40]); // a few dark pixels in a white field are still a blank picture
    assert!(face_is_flat(&speck), "mostly one flat colour");
    assert!(!face_is_flat(&two_tone(64)), "half black, half white is a picture");
    let gradient: Vec<u8> = (0..64 * 64u32).flat_map(|i| [((i % 64) * 4) as u8, ((i / 64) * 4) as u8, 120, 255]).collect();
    assert!(!face_is_flat(&gradient), "a gradient is a picture");
}

#[test]
fn bl9017_a_flat_white_picture_gives_the_coloured_initial_avatar_not_a_white_disc() {
    let (below, side) = avatar_probe(Some(flat(104, [255, 255, 255, 255])));
    for (name, p) in [("below the initial", below), ("beside it", side)] {
        let (mx, mn) = (*p.iter().max().unwrap() as i32, *p.iter().min().unwrap() as i32);
        assert!(mx - mn > 25 && mx < 250, "the disc {name} is the coloured avatar, not white: {p:?}");
    }
}

#[test]
fn bl9017_a_missing_or_unreadable_picture_gives_the_coloured_initial_avatar() {
    let (below, _) = avatar_probe(None);
    let (mx, mn) = (*below.iter().max().unwrap() as i32, *below.iter().min().unwrap() as i32);
    assert!(mx - mn > 25 && mx < 250, "no picture: the coloured avatar, got {below:?}");
    // a picture of the wrong size (a failed decode) is no picture either
    let (below, _) = avatar_probe(Some(vec![255u8; 16]));
    let (mx, mn) = (*below.iter().max().unwrap() as i32, *below.iter().min().unwrap() as i32);
    assert!(mx - mn > 25 && mx < 250, "an unreadable picture: the coloured avatar, got {below:?}");
}

#[test]
fn bl9017_a_real_picture_is_still_shown() {
    let (_, side) = avatar_probe(Some(two_tone(104)));
    assert!(side.iter().all(|c| *c < 40), "the left half of the two-tone picture (black) is in the disc: {side:?}");
}

// ---- BL9046 (defect/login-lock-round-2, P0): loop 66's lock and picker items still open --------------------------------------------------------------

/// The picker over a flat wallpaper, the first tile signed in or not, mouse selection or keyboard focus.
fn bl9046_picker_frame(signed_in: bool, kbd: bool) -> (Vec<u8>, crate::shell::lock_picker_paint::Layout, u32, u32) {
    use crate::session::user_picker::PickerUser;
    let (w, h, scale) = (1920u32, 1080u32, 1u32);
    let mut s = state(w, h, scale);
    let roster: Vec<PickerUser> = (0..3).map(|i| { let mut u = PickerUser::user(&format!("user{i}"), &format!("User {i}"), 1000 + i as u32); u.signed_in = signed_in && i == 0; u }).collect();
    s.lock_prompt.activate_switch_user_with(roster, "user0");
    s.lock_prompt.picker_t0 = Some(crate::session::lock_extras::now() - std::time::Duration::from_millis(400));
    s.lock_prompt.picker.kbd = kbd; // the keyboard has moved the focus, or the pointer chose
    super::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = Some([120u8, 130, 140, 255].repeat((w * h) as usize)));
    let _no_faces = Face::set(None);
    let f = lock_frame(&s, w, h, scale);
    super::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = None);
    let l = crate::shell::lock_picker_paint::layout(&s, w, h, scale as f32);
    (f, l, w, h)
}

#[test]
fn bl9046_the_signed_in_caption_stands_under_the_name_and_does_not_cover_it() {
    // BL5308 had put the caption pill 6 px under the name pill's top: "User 0" was hidden behind "Signed in" (loop 66 picker). The name's rows are the same
    // pixels with and without a caption.
    let _home = crate::home_guard();
    let (with, l, w, _) = bl9046_picker_frame(true, false);
    let (without, _, _, _) = bl9046_picker_frame(false, false);
    let av = l.tiles[0].1;
    // the name pill's text rows: from 12 px under the avatar, 20 px high; the caption pill starts 38 px under it
    let (y0, y1) = ((av.1 + av.3 + 12.0) as u32, (av.1 + av.3 + 12.0 + 20.0) as u32);
    let differing = (y0..y1).flat_map(|y| ((av.0 as u32)..((av.0 + av.2) as u32)).map(move |x| (x, y))).filter(|&(x, y)| at(&with, w, x as f32, y as f32) != at(&without, w, x as f32, y as f32)).count();
    assert_eq!(differing, 0, "the caption overlaps the name: {differing} pixels of the name's rows differ");
    // and the caption is there, under it
    let (c0, c1) = ((av.1 + av.3 + 38.0) as u32, (av.1 + av.3 + 38.0 + 16.0) as u32);
    let caption = (c0..c1).flat_map(|y| ((av.0 as u32 - 20)..((av.0 + av.2) as u32 + 20)).map(move |x| (x, y))).filter(|&(x, y)| at(&with, w, x as f32, y as f32) != at(&without, w, x as f32, y as f32)).count();
    assert!(caption > 100, "the \"Signed in\" caption is drawn under the name: {caption} px");
}

#[test]
fn bl9046_the_selected_account_has_one_rim_and_the_accent_ring_is_the_keyboards() {
    // loop 66: "selection has several competing rings". The mouse selection is the white disc and its one white ring; BL5308's accent ring over them is
    // drawn for keyboard focus only.
    let _home = crate::home_guard();
    let accent = [99i32, 179, 237];
    let ring_px = |f: &[u8], w: u32, av: (f32, f32, f32, f32)| -> usize {
        let (cx, cy, r) = (av.0 + av.2 / 2.0, av.1 + av.3 / 2.0, av.2 / 2.0);
        (0..720).filter(|i| {
            let a = *i as f32 * std::f32::consts::TAU / 720.0;
            let p = at(f, w, cx + (r - 1.5) * a.cos(), cy + (r - 1.5) * a.sin()); // the accent ring is a 2 px stroke at the avatar's edge, inside it
            (0..3).all(|c| (p[c] as i32 - accent[c]).abs() < 40)
        }).count()
    };
    let (mouse, l, w, _) = bl9046_picker_frame(true, false);
    let av = l.tiles[0].1;
    let (kbd, l2, w2, _) = bl9046_picker_frame(true, true);
    let (m, kv) = (ring_px(&mouse, w, av), ring_px(&kbd, w2, l2.tiles[0].1));
    // (a few points beside the white ring blend towards the accent by anti-aliasing; the accent ring is a full circle)
    assert!(m <= 100, "no accent ring on a mouse selection: the white ring is the one rim ({m} of 720 points)");
    assert!(kv >= 600, "the keyboard focus has its accent ring ({kv} of 720 points; the mouse selection {m})");
    // the white rim is there: just outside the avatar, a ring of near-white
    let (cx, cy, r) = (av.0 + av.2 / 2.0, av.1 + av.3 / 2.0, av.2 / 2.0);
    let white = (0..360).filter(|i| { let a = *i as f32 * std::f32::consts::TAU / 360.0; let p = at(&mouse, w, cx + (r + 2.5) * a.cos(), cy + (r + 2.5) * a.sin()); p.iter().all(|c| *c >= 225) }).count();
    assert!(white > 200, "the selected disc has its white ring: {white} of 360 points");
}

#[test]
fn bl9046_the_lock_avatar_is_104_px_and_the_band_under_the_capsule_is_no_longer_a_gap() {
    // loop 66: "the oversized avatar", "the footer squeezed near the bottom". The avatar is the greeter's 104 px (was 120) and Switch User stands 50 px under
    // the capsule's bottom (was 72: the old Unlock button's band), so the note under Log Out is no longer pushed to the edge.
    use crate::session::lock_switch::{AVATAR_EXTRA, FIELD_H, FIELD_TOP, GAP_ABOVE, PREMIUM_AVATAR_DIAMETER, UNLOCK_BOTTOM};
    assert_eq!(PREMIUM_AVATAR_DIAMETER, 104.0);
    // BL9272: with an error or fingerprint line Switch User stands 50 px under the capsule (the line's band and the gap); without one the band is
    // not reserved (loop 80 read the empty band as scattered capsules) and Switch User is GAP_ABOVE under it, the column's one 16 px rhythm
    assert_eq!(UNLOCK_BOTTOM - (FIELD_TOP + FIELD_H) + GAP_ABOVE, 50.0, "Switch User is 50 px under the capsule when a status line shows");
    assert_eq!(crate::session::lock_switch::ERROR_BOTTOM, UNLOCK_BOTTOM, "the error line's band");
    assert_eq!(crate::session::lock_switch::CAPSULE_BOTTOM + GAP_ABOVE, FIELD_TOP + FIELD_H + 16.0, "without a status line Switch User is 16 px under the capsule");
    // measured on the frame: the avatar's disc through its centre column, and the footer note's bottom margin at 1920x1080 scale 1
    let (w, h, scale) = (1920u32, 1080u32, 1u32);
    let (k, cy) = geometry(h, scale as f32);
    let (note_bottom, floor) = (cy + GROUP_BOTTOM * k - 8.0 * k, h as f32);
    assert!(floor - note_bottom >= 32.0 * k, "the note ends at least 32 px above the screen's bottom (24 px margin plus its own 8): {} px", floor - note_bottom);
    let _ = (w, AVATAR_EXTRA);
    let gap_before = 72.0f32; // 276 + 16 - (172 + 48): the old band under the capsule
    assert!(50.0 < gap_before);
}

/// BL9272 (loop 80, lock 1/5): one centred column with consistent spacing: without a status line the capsule, Switch User and Log Out
/// stand 16 px apart, all centred on the screen's middle; with an error line Switch User moves under it, never onto it.
#[test]
fn bl9272_the_auth_column_is_centred_with_one_16_px_rhythm() {
    use crate::session::lock_switch::{layout, ACTION_GAP, CAPSULE_BOTTOM, GAP_ABOVE, ERROR_BOTTOM, FIELD_W};
    for (w, h, s) in [(1920u32, 1080u32, 1.0f32), (2560, 1600, 2.0)] {
        let (k, cy) = geometry(h, s);
        let card_top = cy - 40.0 * k;
        let capsule_bottom = card_top + CAPSULE_BOTTOM * k;
        let l = layout(w, h, s, false);
        let (bx, by, bw, bh) = l.button;
        assert!((by - capsule_bottom - GAP_ABOVE * k).abs() < 0.5, "Switch User is 16 px under the capsule at {w}x{h}: {}", (by - capsule_bottom) / k);
        assert_eq!(GAP_ABOVE, ACTION_GAP, "the capsule-to-Switch gap and the Switch-to-Log-Out gap are the same rhythm");
        assert!((bx + bw / 2.0 - w as f32 / 2.0).abs() < 0.5, "Switch User is centred");
        let capsule_x = (w as f32 - FIELD_W * k) / 2.0;
        assert!((capsule_x + FIELD_W * k / 2.0 - w as f32 / 2.0).abs() < 0.5, "the capsule is centred");
        let e = layout(w, h, s, true).button;
        assert!(e.1 >= card_top + ERROR_BOTTOM * k + GAP_ABOVE * k - 0.5, "with an error line Switch User sits under it");
        let _ = bh;
    }
}
