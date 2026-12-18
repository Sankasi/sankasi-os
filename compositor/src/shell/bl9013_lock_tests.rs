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
        let clock = clock_block_bottom(h, scale as f32);
        assert!(top >= clock + CLOCK_GAP * k - 1.0, "the avatar starts under the clock at {w}x{h} scale {scale}: top {top}, clock block ends {clock}");
        // BL10025: the bottom row stands under the group, whole, inside the frame
        for r in crate::session::lock_switch::mac(w, h, scale as f32).actions {
            assert!(r.1 >= bottom - 1.0 && r.1 + r.3 <= h as f32 && r.0 >= 0.0 && r.0 + r.2 <= w as f32, "the bottom row at {w}x{h} scale {scale}: {r:?} under {bottom} of {h}");
        }
    }
}

#[test]
fn bl9013_the_name_on_a_white_wallpaper_is_readable_at_both_scales() {
    for (w, h, scale) in [(1920u32, 1080u32, 1u32), (1920, 1080, 2), (1280, 720, 1)] {
        let _wp = Wallpaper::white(w, h);
        let f = lock_frame(&state(w, h, scale), w, h, scale);
        // BL10025: no pill: the soft shadow hugs the letters. The darkest pixel beside the text carries it
        let g = crate::session::lock_switch::mac(w, h, scale as f32);
        let tw = FontCache::with_weight(sankasi_toolkit::login_mac::NAME_PX * g.k, 600).measure("robin");
        let (x0, x1) = ((w as f32 / 2.0 - tw / 2.0) as u32, (w as f32 / 2.0 + tw / 2.0) as u32);
        let (y0, y1) = (g.name.1 as u32, (g.name.1 + g.name.3) as u32);
        let best = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).map(|(x, y)| contrast_with_white(at(&f, w, x as f32, y as f32))).fold(0.0f32, f32::max);
        assert!(best >= 3.0, "the name's letters have {best:.2}:1 beside them on a white wallpaper at {w}x{h} scale {scale}");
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
        let c = crate::session::lock_switch::mac(w, h, scale as f32).clock;
        let pts = sankasi_toolkit::login_glass::halo_points(w, h, &crate::session::lock_screen::format_clock(), c.time_px, 700, c.time_top);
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
    let _no_faces = Face::set(None); // the review frames show the initials, whatever pictures other tests left in the environment
    for (name, scale, picker) in [("lock-card", 2u32, false), ("lock-picker", 2, true), ("lock-card-1x", 1, false)] {
        let s = if picker { picker_state(w, h, scale) } else { state(w, h, scale) };
        let f = lock_frame(&s, w, h, scale);
        let mut ppm = b"P6\n1920 1080\n255\n".to_vec();
        for c in f.chunks_exact(4) { ppm.extend_from_slice(&c[..3]); }
        std::fs::write(format!("{dir}/checker-{name}.ppm"), ppm).unwrap();
    }
    super::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = None);
}


// ---- BL9017: an account picture that is missing, unreadable or mostly one flat colour gives way to the initials ----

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
    let (cx, acy) = (w as f32 / 2.0, cy - 40.0 * k + 60.0 * k); // the avatar's centre is 60 px under the group's top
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

/// BL10025: the disc behind the initials is a neutral mid grey, whatever the name.
fn assert_neutral(p: [u8; 3], what: &str) {
    let (mx, mn) = (*p.iter().max().unwrap() as i32, *p.iter().min().unwrap() as i32);
    assert!(mx - mn <= 16 && mx < 200 && mn > 40, "{what}: the neutral disc, got {p:?}");
}

#[test]
fn bl9017_a_flat_white_picture_gives_the_initials_not_a_white_disc() {
    let (below, side) = avatar_probe(Some(flat(96, [255, 255, 255, 255])));
    assert_neutral(below, "below the initial");
    assert_neutral(side, "beside the initial");
}

#[test]
fn bl9017_a_missing_or_unreadable_picture_gives_the_initials() {
    assert_neutral(avatar_probe(None).0, "no picture");
    // a picture of the wrong size (a failed decode) is no picture either
    assert_neutral(avatar_probe(Some(vec![255u8; 16])).0, "an unreadable picture");
}

#[test]
fn bl9017_a_real_picture_is_still_shown() {
    let (_, side) = avatar_probe(Some(two_tone(96)));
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

// ---- BL10025 (owner, "login and lock screen still looks nothing like macOS") -------------------------------------------------------------------------

/// The owner's scale and a plain screen: physical size and scale.
const BL10025_SCREENS: [(u32, u32, u32); 2] = [(2880, 1920, 2), (1920, 1080, 1)];

#[test]
fn bl10025_nothing_is_on_the_avatar_and_the_bottom_row_is_where_the_pointer_finds_it() {
    use sankasi_toolkit::login_mac::BottomAction;
    let apart = |a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)| a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1;
    for (w, h, scale) in BL10025_SCREENS.into_iter().chain(SIZES) {
        let mut s = state(w, h, scale);
        s.lock_prompt.user_count = 2;
        let g = crate::session::lock_switch::mac(w, h, scale as f32);
        let row = crate::session::lock_switch::actions(&s, scale as f32);
        assert_eq!(row.iter().map(|r| r.0).collect::<Vec<_>>(), BottomAction::ALL.to_vec(), "Sleep, Restart, Shut Down and Switch User");
        for (what, r) in &row {
            assert!(apart(g.avatar, *r) && apart(g.field, *r) && apart(g.name, *r), "{what:?} {r:?} is on the group at {w}x{h} scale {scale}");
            let (x, y) = ((r.0 + r.2 / 2.0) / scale as f32, (r.1 + r.3 / 2.0) / scale as f32);
            assert_eq!(crate::session::lock_switch::action_at(&s, x as f64, y as f64), Some(*what));
        }
        assert!(apart(g.avatar, g.name) && apart(g.avatar, g.field) && g.clock.bottom <= g.avatar.1, "at {w}x{h} scale {scale}");
        // the avatar is where the pointer finds nothing: Switch User was on its lower half
        for f in [0.1f32, 0.5, 0.95] {
            let (x, y) = ((g.avatar.0 + g.avatar.2 / 2.0) / scale as f32, (g.avatar.1 + g.avatar.3 * f) / scale as f32);
            assert_eq!(crate::session::lock_switch::action_at(&s, x as f64, y as f64), None);
        }
    }
}

#[test]
fn bl10025_the_avatar_is_whole_the_name_has_no_pill_and_the_field_no_border() {
    for (w, h, scale) in BL10025_SCREENS {
        super::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = Some([47u8, 127, 180, 255].repeat((w * h) as usize)));
        let _no_faces = Face::set(None);
        let mut s = state(w, h, scale);
        s.lock_prompt.user_count = 2;
        let f = lock_frame(&s, w, h, scale);
        super::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = None);
        let g = crate::session::lock_switch::mac(w, h, scale as f32);
        let px = |x: f32, y: f32| at(&f, w, x, y).map(i32::from);
        let near = |a: [i32; 3], b: [i32; 3], d: i32| (0..3).all(|i| (a[i] - b[i]).abs() <= d);
        // the disc is the neutral grey all the way round, the lower half too
        let (cx, cy, r) = (g.avatar.0 + g.avatar.2 / 2.0, g.avatar.1 + g.avatar.3 / 2.0, g.avatar.2 * 0.44);
        for i in 0..72 {
            let a = i as f32 * std::f32::consts::TAU / 72.0;
            assert_neutral(px(cx + r * a.cos(), cy + r * a.sin()).map(|c| c as u8), "the edge of the avatar");
        }
        let mid = g.name.1 + g.name.3 / 2.0;
        let bare = px(g.field.0 - 60.0 * g.k, mid);
        for x in [0.0, 20.0, 200.0, 220.0] {
            assert!(near(px(g.field.0 + x * g.k, mid), bare, 3), "{w}x{h}: nothing behind the name");
        }
        let x = g.field.0 + 24.0 * g.k;
        let fill = px(x, g.field.1 + 5.0 * g.k);
        assert!(fill[0] > px(x, g.field.1 - 4.0 * g.k)[0] + 15, "{w}x{h}: the capsule is there");
        for y in (g.field.1 - 3.0 * g.k) as u32..(g.field.1 + 5.0 * g.k) as u32 {
            let p = px(x, y as f32);
            assert!((0..3).all(|i| p[i] <= fill[i] + 3), "{w}x{h}: a border at {y}: {p:?} over {fill:?}");
        }
    }
}

#[test]
fn bl10025_sleep_acts_at_once_and_restart_and_shut_down_on_the_second_press() {
    use sankasi_toolkit::login_mac::BottomAction;
    let mut s = state(1920, 1080, 1);
    let p = &mut s.lock_prompt;
    p.press_power(BottomAction::Sleep);
    assert_eq!(p.take_power_request(), Some(BottomAction::Sleep));
    for (a, other) in [(BottomAction::Restart, BottomAction::ShutDown), (BottomAction::ShutDown, BottomAction::Restart)] {
        p.press_power(a);
        assert_eq!((p.take_power_request(), p.power_armed()), (None, Some(a)), "the first press asks");
        assert!(p.power_question().unwrap().contains(a.label()));
        p.press_power(other);
        assert_eq!((p.take_power_request(), p.power_armed()), (None, Some(other)), "another control asks for itself");
        p.type_char('x');
        assert_eq!(p.power_armed(), None, "typing takes the question back");
        p.press_power(a);
        p.press_power(a);
        assert_eq!((p.take_power_request(), p.power_armed()), (Some(a), None), "the second press does it");
        assert_eq!(p.take_power_request(), None, "once");
    }
}
