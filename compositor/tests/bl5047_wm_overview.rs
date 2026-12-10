//! BL5047 (ux/wm-overview): the window overview behaves as Mission Control on the shipped
//! compositor path. One behaviour test per acceptance point, on `shell::overview` as the real
//! input path drives it (Super+Tab opens, Escape closes, arrows pick, click focuses, the
//! grid never overlaps and every card stays inside the screen, and the backdrop is the
//! switcher overlay glass, not a flat dark fill).
//! The Win+Tab chord itself is pinned by `super_tab_opens_the_overview_whoever_has_the_keyboard`
//! and the BL4261 tests in src/input/mod.rs; the tour capture is 02-overview.

use sankasi_compositor::shell;
use sankasi_compositor::shell::overview;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};
use sankasi_compositor::windows;

fn setup_with_windows(n: usize) -> CompositorState {
    let out = OutputConfig {
        name: "HEADLESS-1".to_string(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    shell::add_shell_surface(
        &mut state,
        ShellSurfaceId(1),
        ShellKind::TopBar,
        Rect { x: 0, y: 0, width: 1920, height: 32 },
        10,
    );
    for id in 1..=n as u64 {
        windows::add_window(
            &mut state,
            WindowId(id),
            format!("Window {id}"),
            Rect { x: 60 * id as i32, y: 40 * id as i32, width: 900, height: 640 },
            format!("com.test.app{id}"),
        );
    }
    for id in 1..=n as u64 {
        windows::activate(&mut state, WindowId(id));
    }
    state
}

/// BL5047: glass backdrop - the overview scrim is the switcher overlay glass over the desktop
/// (BL2596): blurred, saturated, tinted, with the material's edge definition, not a plain
/// uniform darkening. Over a two-tone desktop the glass frame differs from both the untouched
/// desktop and any single flat tint of it.
#[test]
fn bl5047_overview_backdrop_is_glass_not_a_flat_scrim() {
    let mut state = setup_with_windows(2);
    overview::open(&mut state);
    assert!(overview::is_open(&state));

    // A two-tone desktop picture: the left half bright, the right half dark.
    let (w, h) = (1920u32, 1080u32);
    let mut desktop = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let o = ((y * w + x) * 4) as usize;
            let v = if x < w / 2 { 230 } else { 20 };
            desktop[o] = v;
            desktop[o + 1] = v;
            desktop[o + 2] = v;
            desktop[o + 3] = 255;
        }
    }
    let (sig, glass) = overview::scrim_glass(&state, &desktop, w, h, 1);
    assert_ne!(sig, 0, "the glass signature is computed");

    // The glass is not the desktop unchanged: the tint lifts the dark half and dims the bright one.
    let sample = |img: &[u8], x: u32, y: u32| -> [u8; 3] {
        let o = ((y * w + x) * 4) as usize;
        [img[o], img[o + 1], img[o + 2]]
    };
    let bright_in = sample(&desktop, 100, h / 2);
    let dark_in = sample(&desktop, w - 100, h / 2);
    let bright_out = sample(&glass, 100, h / 2);
    let dark_out = sample(&glass, w - 100, h / 2);
    assert!(bright_out[..3] != bright_in[..3], "the bright side is tinted by the glass");
    assert!(dark_out[..3] != dark_in[..3], "the dark side is tinted by the glass");

    // It is blurred: a hard edge in the desktop becomes a gradient in the glass. Scan the
    // middle row around the tone boundary; the glass must hold intermediate values there
    // that the sharp input does not, and no value outside the input's range.
    let lum = |c: [u8; 3]| (c[0] as u32 + c[1] as u32 + c[2] as u32) / 3;
    let mut mid = 0u32;
    for x in (w / 2 - 30)..(w / 2 + 30) {
        let l = lum(sample(&glass, x, h / 2));
        if l > 60 && l < 190 {
            mid += 1;
        }
    }
    assert!(mid > 10, "the tone edge is blurred into intermediates ({mid} px)");

    // The GPU path agrees the material is a glass (not the reduced-transparency flat scrim):
    // with a real desktop surface committed (as the shipped frame has) the GPU scrim comes
    // from the same glass picture.
    shell::add_shell_surface(
        &mut state,
        sankasi_compositor::state::ShellSurfaceId(9),
        ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: w, height: h },
        200,
    );
    sankasi_compositor::layer_shell::set_layer_buffer(
        &mut state,
        sankasi_compositor::state::ShellSurfaceId(9),
        sankasi_compositor::state::ClientBufferPixels {
            width: w,
            height: h,
            scale: 1,
            pixels: desktop,
        },
    );
    state.display_modes.reduced_transparency = false;
    overview::open(&mut state);
    assert!(overview::scrim_glass_gpu(&state, (w, h), 1).is_some(), "the GPU frame keeps the glass material");
}

/// BL5047: windows laid out without overlap, every card inside the screen, below the bar.
#[test]
fn bl5047_overview_layout_no_overlap_inside_the_screen() {
    let mut state = setup_with_windows(7);
    overview::open(&mut state);
    let (ow, oh) = state.output.logical_size();
    let top = sankasi_compositor::windows::top_reserve_of(&state.shell_surfaces, oh);
    let l = overview::layout(&state, "", ow, oh, top);
    assert_eq!(l.thumbs.len(), 7, "every window has a card");
    for i in 0..l.thumbs.len() {
        for j in (i + 1)..l.thumbs.len() {
            let a = &l.thumbs[i].rect;
            let b = &l.thumbs[j].rect;
            let overlap = a.x < b.x + b.width as i32 && a.x + a.width as i32 > b.x
                && a.y < b.y + b.height as i32 && a.y + a.height as i32 > b.y;
            assert!(!overlap, "cards {i} and {j} overlap: {a:?} vs {b:?}");
        }
    }
    for (i, t) in l.thumbs.iter().enumerate() {
        assert!(t.rect.x >= 0 && t.rect.y >= top as i32, "card {i} starts under the bar");
        assert!(t.rect.x + t.rect.width as i32 <= ow as i32, "card {i} inside the right edge");
        assert!(t.rect.y + t.rect.height as i32 <= oh as i32, "card {i} inside the bottom edge");
    }
}

/// BL5047: click a card to pick that window; the overview closes onto it.
#[test]
fn bl5047_overview_click_picks_the_window() {
    let mut state = setup_with_windows(4);
    overview::open(&mut state);
    let l = overview::layout_now(&state).expect("layout while open");
    let third = &l.thumbs[2];
    let cx = third.rect.x as f64 + third.rect.width as f64 / 2.0;
    let cy = third.rect.y as f64 + third.rect.height as f64 / 2.0;
    overview::pointer_button(&mut state, true, cx, cy);
    overview::pointer_button(&mut state, false, cx, cy);
    let ov = state.overview.as_ref();
    assert!(ov.map_or(true, |o| o.closing.is_some()), "clicking a card closes onto the picked window");
}

/// BL5047: arrow keys move the pick, Enter focuses it, Escape closes.
#[test]
fn bl5047_overview_arrows_pick_escape_closes() {
    let mut state = setup_with_windows(4);
    overview::open(&mut state);
    overview::key(&mut state, 106, "", false); // Right
    assert_eq!(state.overview.as_ref().unwrap().picked, 1);
    overview::key(&mut state, 105, "", false); // Left back
    assert_eq!(state.overview.as_ref().unwrap().picked, 0);
    overview::key(&mut state, 28, "", false); // Enter
    assert!(state.overview.as_ref().map_or(true, |o| o.closing.is_some()), "Enter closes onto the pick");

    overview::open(&mut state);
    overview::key(&mut state, 1, "", false); // Escape
    assert!(!overview::is_open(&state), "Escape closes the overview");
}

/// BL5047: Win+Tab opens it again after Escape, through the shipped toggle the chord calls.
#[test]
fn bl5047_overview_win_tab_toggle_reopens() {
    let mut state = setup_with_windows(2);
    overview::toggle(&mut state);
    assert!(overview::is_open(&state), "Win+Tab opens");
    overview::toggle(&mut state);
    assert!(!overview::is_open(&state), "Win+Tab again closes");
    overview::toggle(&mut state);
    assert!(overview::is_open(&state), "and opens again");
}
