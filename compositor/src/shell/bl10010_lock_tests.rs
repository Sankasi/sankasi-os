//! BL10010 (owner/lock-screen-buttons-over-avatar, P0): the lock screen the verifier saw on PC5 (build be61ee3) still carried the old card: a red
//! Log Out pill, the sentence "Switch User keeps your session locked." and both lying on top of the avatar and the name, so the name could not be
//! read. Those came from a stale-tree commit that put `lock_switch.rs` and `shell/mod.rs` back (BL9998). The lock screen now takes every rectangle
//! from `sankasi_toolkit::login_mac` through `lock_switch`, so the buttons stand in the bottom row and nothing is drawn over the avatar or the name.
//! Rendered through the real `lock_frame` over a flat wallpaper, where the backdrop is one known colour and anything drawn shows up.
use super::lock_frame;
use crate::session::lock_switch;
use crate::state::{CompositorState, OutputConfig};

/// A flat blue wallpaper: no red in it, so any red pixel in the frame is a control, and flat, so the dimmed backdrop is one colour.
fn flat_wallpaper(w: u32, h: u32) -> Vec<u8> {
    vec![70u8, 110, 150, 255].into_iter().cycle().take((w * h * 4) as usize).collect()
}

struct Wallpaper;
impl Wallpaper {
    fn flat(w: u32, h: u32) -> Wallpaper {
        super::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = Some(flat_wallpaper(w, h)));
        Wallpaper
    }
}
impl Drop for Wallpaper {
    fn drop(&mut self) {
        super::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = None);
    }
}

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
    s.display_modes.reduced_motion = true;
    s.lock_prompt.settle_motion();
    s
}

fn at(f: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [f[i], f[i + 1], f[i + 2]]
}

fn overlaps(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// The red of the old Log Out pill and of an error: red well above its own green and blue.
fn is_red(c: [u8; 3]) -> bool {
    let (r, g, b) = (c[0] as i32, c[1] as i32, c[2] as i32);
    r > 130 && r - g > 50 && r - b > 50
}

const SIZES: [(u32, u32, u32); 4] = [(1920, 1080, 1), (1920, 1080, 2), (1280, 720, 1), (2560, 1440, 2)];

#[test]
fn bl10010_no_log_out_pill_is_painted_on_the_lock_screen() {
    for (w, h, scale) in SIZES {
        let _wp = Wallpaper::flat(w, h);
        let f = lock_frame(&state(w, h, scale), w, h, scale);
        let g = lock_switch::mac(w, h, scale as f32);
        // the whole frame, not only the group: the pill used to sit under the avatar, where nothing belongs but the bottom row
        let mut reds = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let c = at(&f, w, x, y);
                if is_red(c) { reds.push((x, y, c)); }
            }
        }
        assert!(reds.is_empty(), "{w}x{h} scale {scale}: {} red pixels, the first {:?}: a red Log Out pill or error is painted; the layout is {g:?}", reds.len(), reds.first());
    }
}

#[test]
fn bl10010_nothing_is_drawn_over_the_avatar_or_the_name() {
    for (w, h, scale) in SIZES {
        let _wp = Wallpaper::flat(w, h);
        let s = state(w, h, scale);
        let f = lock_frame(&s, w, h, scale);
        let g = lock_switch::mac(w, h, scale as f32);
        let backdrop = at(&f, w, 3, h - 4); // the corner: nothing but the dimmed wallpaper is ever there
        let same = |c: [u8; 3]| (0..3).all(|i| (c[i] as i32 - backdrop[i] as i32).unsigned_abs() <= 2);
        // the row of the avatar and of the name, outside the group's own width: the old buttons and sentence were wider than the group
        let group_half = (g.field.2 / 2.0 + 24.0 * g.k) as i32;
        let cx = w as i32 / 2;
        let band = (g.avatar.1 as i32)..(g.name.1 + g.name.3) as i32;
        for y in band {
            for x in 0..w as i32 {
                if (x - cx).abs() < group_half { continue; }
                assert!(same(at(&f, w, x as u32, y as u32)), "{w}x{h} scale {scale}: something is drawn at {x},{y} beside the avatar and the name ({:?} over {backdrop:?})", at(&f, w, x as u32, y as u32));
            }
        }
        // and the band between the status line and the bottom row, where the sentence "Switch User keeps your session locked." used to stand
        let from = (g.status.1 + g.status.3) as i32 + 2;
        let to = g.actions.iter().map(|r| r.1).fold(f32::MAX, f32::min) as i32 - 2;
        assert!(to > from, "{w}x{h} scale {scale}: no room between the status line ({}) and the bottom row ({})", g.status.1 + g.status.3, to + 2);
        for y in from..to {
            for x in 0..w as i32 {
                assert!(same(at(&f, w, x as u32, y as u32)), "{w}x{h} scale {scale}: the sentence's band still carries something at {x},{y} ({:?})", at(&f, w, x as u32, y as u32));
            }
        }
    }
}

#[test]
fn bl10010_the_bottom_row_clears_the_avatar_the_name_the_field_and_the_status_line() {
    for h in [600u32, 720, 768, 1080, 1440, 2160] {
        for scale in [1u32, 2] {
            let w = h * 16 / 9;
            let g = lock_switch::mac(w, h, scale as f32);
            let group = [(g.avatar, "avatar"), (g.name, "name"), (g.field, "password field"), (g.status, "status line")];
            for (r, other) in g.actions.iter().enumerate() {
                for (rect, name) in &group {
                    assert!(!overlaps(*other, *rect), "{w}x{h} scale {scale}: the bottom row's control {r} {other:?} is on the {name} {rect:?}");
                }
            }
            // every control whole inside the frame
            for (i, r) in g.actions.iter().enumerate() {
                assert!(r.0 >= 0.0 && r.1 >= 0.0 && r.0 + r.2 <= w as f32 && r.1 + r.3 <= h as f32, "{w}x{h} scale {scale}: control {i} {r:?} is off the frame");
            }
            assert_eq!(g.actions.len(), 4, "{w}x{h} scale {scale}: Sleep, Restart, Shut Down and Switch User");
        }
    }
}

/// The old card came back on main when a stale-tree commit reverted these two files (BL9998: a46a19bb68). This guard fails the moment that happens
/// again, whatever the cause.
#[test]
fn bl10010_the_old_card_is_not_back_in_the_lock_screen_source() {
    let shell = include_str!("mod.rs");
    let start = shell.find("fn lock_frame_view(").expect("lock_frame_view exists");
    let end = shell[start..].find("\n}\n").map(|i| start + i).unwrap_or(shell.len());
    let body = &shell[start..end];
    for gone in ["Log Out", "Switch User keeps", "log_out_pill", "session locked."] {
        assert!(!body.contains(gone), "BL10010: the lock screen paints {gone:?} again: a stale tree put the old card back");
    }
    assert!(body.contains("lock_switch::mac("), "BL10010: the lock screen must take its layout from lock_switch::mac (login_mac)");
    let switch = include_str!("../session/lock_switch.rs");
    assert!(switch.contains("sankasi_toolkit::login_mac"), "BL10010: lock_switch.rs must lay out through sankasi_toolkit::login_mac");
    assert!(switch.contains("BottomAction::ALL"), "BL10010: the bottom row is Sleep, Restart, Shut Down and Switch User; Log Out is not on the lock screen");
}
